import type { Plugin } from "vite";
export declare function shapes(svg: string, viewBox: string): unknown[] | null;
export declare function chosen(set: string): Set<string>;
export declare function catalog(set: string): Promise<{ icons: [string, string, unknown[]][]; skipped: number }>;
export declare function folderIcons(): Plugin;
