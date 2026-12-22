// Freezes the built-in Object.prototype of the app's main window before any
// of the app's code runs (index.html loads this ahead of the app), so no
// library can plant a property that every object would then inherit
// (prototype pollution). Like bolting the office furniture to the floor.
//
// Tauri's own `freezePrototype` setting did this, but on Windows it also
// reaches every frame of the page, the hidden one Mermaid draws in
// included, and Mermaid's libraries cannot load in a frozen window
// (src/code/mermaidDraw.ts). Done here, the freeze stays in the main window
// on every system.
"use strict";
Object.freeze(Object.prototype);
