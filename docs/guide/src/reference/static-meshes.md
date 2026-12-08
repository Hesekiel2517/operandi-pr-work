<!-- help-ids: item.setType ; template: concept ; since: 0.1.0 -->
# Static meshes

A **Static Mesh** is a mesh you can place but not edit. It is for very dense models, such as CAD exports and scans, that you want in the scene as they are.

## What a static mesh holds

Polygons with more than three sides are cut into triangles when the item becomes a static mesh. If a polygon can't be triangulated, the static mesh keeps it as it is. Each polygon keeps its material. Morph maps are left out.

## What you can do with one

| You can | You can't |
|---|---|
| Move, rotate and scale the item | Select its points, edges or polygons |
| Show, hide and lock it | Edit it with any tool or command |
| Parent it and parent items to it | |
| Duplicate, delete and render it | |

A command that would change a static mesh's geometry is refused, and the scene stays as it was. The message tells you to change the item's type first.

## Changing an item's type

1. Right-click a mesh item in the **Items** list.
2. Choose **Change Type > Static Mesh**.

**Change Type > Mesh** makes it editable again with the polygons stored in the static mesh. Use **Undo** after changing an editable mesh to a static mesh to restore its original polygons.

A mesh with subdivision polygons, a Mesh Stack or sculpt levels has to be frozen before it can become a static mesh.

Scripts use `item.setType staticMesh` and `item.setType mesh` on the selected mesh item.

## Importing an OBJ file as static meshes

Turn on **Import as Static Mesh** in the **Import OBJ** options. The file's objects come in as static meshes, packed in file order: small objects share an item until it holds about 10,000 triangles, and the next object starts a new item. An object is never split, however big. Each item is named after its first object. You also get one empty, editable mesh.

**Import Groups as Separate Meshes** is ignored while **Import as Static Mesh** is on.

If triangulation refuses any polygons, the import report gives the number kept untriangulated.

## Tips

- In the **Statistics** panel a static mesh is listed under its own type, **Static Mesh**.
- Changing a big item back to a mesh so you can fix one corner is fine. Change it to a static mesh again when you're done.

## Related

- [OBJ files](obj-files.md)
- [Items list](../panels/items-list.md)
