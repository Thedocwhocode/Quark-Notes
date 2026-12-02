// The folder icon catalogs, built from the icon packages at build time by
// scripts/folder-icons.mjs (see `folderIcons` in vite.config.ts).
declare module "virtual:folder-icons/*" {
  const catalog: import("./lib/folderStyle").IconCatalog;
  export default catalog;
}
