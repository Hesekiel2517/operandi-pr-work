//! The API 4 Python binding runs only inside a dedicated kit child.

use operandi_kit_api::capability::Catalog;
use operandi_kit_api::fixture::{Reply, Request};
use std::path::Path;

pub type Callback = Box<dyn FnMut(Request, Vec<u8>) -> Result<(Reply, Vec<u8>), String>>;

pub struct Binding<'a> {
    pub root: &'a Path,
    pub dependencies: &'a Path,
    pub path: &'a str,
    pub tag: &'a str,
    pub source: &'a [u8],
    pub catalog: &'a Catalog,
    pub wheels: &'a [(&'a str, Option<&'a str>)],
}

pub fn load(binding: Binding<'_>) -> Result<Callback, String> {
    #[cfg(feature = "python")]
    {
        binding_impl::load(binding)
    }
    #[cfg(not(feature = "python"))]
    {
        let _ = binding;
        Err("This build has no Python runtime".into())
    }
}

#[cfg(feature = "python")]
mod binding_impl {
    use super::*;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyList, PyModule};
    use std::collections::BTreeMap;
    use std::ffi::CString;

    pub(super) fn load(binding: Binding<'_>) -> Result<Callback, String> {
        super::super::embed::initialize_interpreter(false)?;
        let (callback, bulk_callback) =
            Python::attach(|py| initialize(py, binding)).map_err(|e| e.to_string())?;
        Ok(Box::new(move |request, bytes| {
            let input = serde_json::to_string(&request).map_err(|e| e.to_string())?;
            let (body, bulk) = Python::attach(|py| -> PyResult<(String, Vec<u8>)> {
                let json = PyModule::import(py, "json")?;
                let request = json.call_method1("loads", (input,))?;
                let (reply, bulk) = if bytes.is_empty() {
                    (callback.call1(py, (request,))?.into_bound(py), Vec::new())
                } else {
                    let callback = bulk_callback.as_ref().ok_or_else(|| {
                        pyo3::exceptions::PyTypeError::new_err("Kit entry has no callback_bulk")
                    })?;
                    callback
                        .call1(py, (request, PyBytes::new(py, &bytes)))?
                        .into_bound(py)
                        .extract()?
                };
                Ok((json.call_method1("dumps", (reply,))?.extract()?, bulk))
            })
            .map_err(|e| e.to_string())?;
            let reply = serde_json::from_str(&body)
                .map_err(|e| format!("Invalid Python kit reply: {e}"))?;
            Ok((reply, bulk))
        }))
    }

    type EntryPoints = (Py<PyAny>, Option<Py<PyAny>>);

    fn initialize(py: Python<'_>, binding: Binding<'_>) -> PyResult<EntryPoints> {
        let Binding {
            root,
            dependencies,
            path,
            tag,
            source,
            catalog,
            wheels,
        } = binding;
        let sys = PyModule::import(py, "sys")?;
        check_tags(py, &sys, tag, wheels)?;
        sys.setattr("stdout", sys.getattr("stderr")?)?;
        sys.setattr("dont_write_bytecode", true)?;
        let paths = sys.getattr("path")?.cast_into::<PyList>()?;
        install_runtime(py, catalog, wheels)?;
        // Python's import machinery only uses strings in sys.path.
        paths.append(root.as_os_str())?;
        paths.append(dependencies.as_os_str())?;
        let error = |e: std::ffi::NulError| pyo3::exceptions::PyValueError::new_err(e.to_string());
        let source = CString::new(source).map_err(error)?;
        let path = root.join(path);
        let filename = CString::new(path.to_string_lossy().as_bytes()).map_err(error)?;
        let module = PyModule::from_code(py, &source, &filename, c"operandi_kit_entry")?;
        let callback = module.getattr("callback")?;
        if !callback.is_callable() {
            return Err(pyo3::exceptions::PyTypeError::new_err(
                "Kit entry needs callback(request)",
            ));
        }
        let bulk = match module.getattr("callback_bulk") {
            Ok(function) if function.is_callable() => Some(function.unbind()),
            Ok(_) => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "callback_bulk must be callable",
                ));
            }
            Err(err) if err.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => None,
            Err(err) => return Err(err),
        };
        Ok((callback.unbind(), bulk))
    }

    fn check_tags(
        py: Python<'_>,
        sys: &Bound<'_, PyModule>,
        tag: &str,
        wheels: &[(&str, Option<&str>)],
    ) -> PyResult<()> {
        let actual: String = sys
            .getattr("implementation")?
            .getattr("cache_tag")?
            .extract()?;
        let error = pyo3::exceptions::PyRuntimeError::new_err;
        if actual != tag {
            return Err(error(format!(
                "Python kit needs {tag}, this build supplies {actual}"
            )));
        }
        let platform = PyModule::import(py, "sysconfig")?
            .call_method0("get_platform")?
            .extract::<String>()?
            .replace(['-', '.'], "_");
        for (name, required) in wheels
            .iter()
            .filter_map(|(name, tag)| tag.map(|tag| (name, tag)))
        {
            if required != platform {
                return Err(error(format!(
                    "{name} needs wheel platform {required}; this Python supplies {platform}"
                )));
            }
        }
        Ok(())
    }

    fn install_runtime(
        py: Python<'_>,
        catalog: &Catalog,
        wheels: &[(&str, Option<&str>)],
    ) -> PyResult<()> {
        // Load the standard-library codec before exposing any kit import paths.
        let json = PyModule::import(py, "json")?;
        let caps: BTreeMap<_, _> = catalog
            .iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect();
        let caps = serde_json::to_string(&caps)
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
        let runtime = PyModule::from_code(
            py,
            c"
def capability(name, major):
    return _capabilities.get(f'{name}@{major}')

def has_dependency(name):
    return name.lower().replace('_', '-') in _dependencies

def target():
    return _target
",
            c"operandi_kit.py",
            c"operandi_kit",
        )?;
        runtime.setattr("_capabilities", json.call_method1("loads", (caps,))?)?;
        let names = wheels.iter().map(|(name, _)| *name).collect::<Vec<_>>();
        runtime.setattr("_dependencies", PyList::new(py, names)?)?;
        runtime.setattr(
            "_target",
            operandi_core::kits::kit_manifest::this_platform(),
        )?;
        Ok(())
    }
}
