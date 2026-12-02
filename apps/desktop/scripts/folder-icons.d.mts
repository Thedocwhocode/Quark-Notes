import type { Plugin } from "vite";
export declare const SETS: Record<string, { viewBox: string; root: Record<string, string> }>;
export declare function shapes(svg: string, viewBox: string): unknown[] | null;
export declare function chosen(set: string): Set<string>;
export declare function catalog(set: string): Promise<{ icons: [string, string, unknown[]][]; skipped: number }>;
export declare function license(set: string): { spdx: string; version: string; text: string };
export declare function folderIcons(): Plugin;
