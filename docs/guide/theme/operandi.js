// go/<help-id>/ that no page claims: the site serves the guide's 404 page
// there (tools/guide_redirects.py writes a redirect for every claimed id).
// Search the guide for the id instead.
(function () {
    var m = location.pathname.match(/^(.*\/)go\/([^\/]+)\/?(?:index\.html)?$/);
    if (!m) return;
    var id = decodeURIComponent(m[2]);
    var query = new URLSearchParams(location.search);
    query.set("search", id);
    location.replace(m[1] + "?" + query.toString());
})();

// Both Help entry points send the enabled features. Keep them for links and
// search within this tab. Web visitors without a build list see the full Guide.
(function () {
    var key = "app-features";
    var enabled = new URLSearchParams(location.search).get(key);
    try {
        if (enabled === null) {
            enabled = sessionStorage.getItem(key);
        } else {
            sessionStorage.setItem(key, enabled);
        }
    } catch {
        // A direct Help link still works when storage is blocked.
    }
    if (enabled === null) return;

    var main = document.querySelector("main");
    if (!main) return;
    var comments = document.createTreeWalker(main, NodeFilter.SHOW_COMMENT);
    while (comments.nextNode()) {
        var marker = comments.currentNode.data.trim().match(/^requires-feature:\s+(\S+)$/);
        if (!marker) continue;
        if (enabled.split(",").includes(marker[1])) return;

        var banner = document.createElement("aside");
        banner.className = "guide-build-notice";
        banner.textContent = "Not in this build yet";
        var heading = main.querySelector("h1");
        if (heading) heading.after(banner);
        else main.prepend(banner);
        return;
    }
})();

// Operandi User Guide footer: "Something wrong? Report it" (a new GitHub
// issue with the page name filled in) and the licence line.
(function () {
    var main = document.querySelector("#mdbook-content main") || document.querySelector("main");
    if (!main) return;
    var heading = main.querySelector("h1");
    var page = heading ? heading.textContent.trim() : document.title;
    var issue = "https://github.com/operandi3d/operandi/issues/new?title=" +
        encodeURIComponent("Guide: " + page) +
        "&body=" + encodeURIComponent("Page: " + page + "\n\nWhat's wrong:\n");
    var footer = document.createElement("footer");
    footer.className = "guide-footer";
    footer.innerHTML =
        '<p>Something wrong? <a href="' + issue + '">Report it</a>.</p>' +
        '<p>Guide text and pictures: <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>. ' +
        'Code snippets and example scripts: GPL v3.</p>';
    main.appendChild(footer);
})();
