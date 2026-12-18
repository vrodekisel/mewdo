import { copyFile, mkdir } from "node:fs/promises";

const debug = "src-tauri/target/debug";
await mkdir(`${debug}/standalone`, { recursive: true });
await copyFile(`${debug}/to-do-widget.exe`, `${debug}/standalone/to-do-widget.exe`);
