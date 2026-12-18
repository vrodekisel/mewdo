import { useEffect, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ArrowLeft, Check, ChevronDown, Minus, Settings, Square, X } from "lucide-react";

const win = getCurrentWindow();
export const widget = win.label === "widget";
export type Translate = (ru: string, en: string) => string;
export type Change = (type: string, fields: Record<string, unknown>) => Promise<boolean>;
const themes = {
  green: ["зелёная", "green"], pink: ["розовая", "pink"],
  blue: ["голубая", "blue"], gray: ["серая", "gray"],
  beige: ["бежевая", "beige"], purple: ["фиолетовая", "purple"],
  dark: ["тёмная", "dark"],
};
export type Preferences = {
  language: "ru" | "en";
  theme: keyof typeof themes;
  reset_time: string;
  notifications: {
    enabled: boolean; deadlines: boolean; events: boolean; daily: boolean;
    pause_fullscreen: boolean; summary_time: string; daily_time: string;
  };
};

const edges = ["North", "South", "West", "East", "NorthWest", "NorthEast", "SouthWest", "SouthEast"] as const;

function PreferencesPage({data, t, change, back}: {
  data: Preferences; t: Translate; change: Change; back: () => void;
}) {
  const [startup, setStartup] = useState<boolean>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    function readStartup() {
      invoke<boolean>("startup_status").then(setStartup).catch(() => setFailed(true));
    }
    readStartup();
    window.addEventListener("focus", readStartup);
    return () => window.removeEventListener("focus", readStartup);
  }, []);

  async function toggle(enable: boolean) {
    try {
      await invoke("change_startup", {enable});
      setStartup(enable);
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }

  const prefs = data.notifications;
  const [previewError, setPreviewError] = useState(false);
  function update(patch: Partial<typeof prefs>) {
    return change("set_notifications", {settings:{...prefs,...patch}});
  }
  function option(key: "enabled"|"deadlines"|"events"|"daily"|"pause_fullscreen", text:string) {
    return <label><input type="checkbox" checked={prefs[key]}
      onChange={e => update({[key]:e.target.checked})}/>{text}</label>;
  }
  function clock(key:"summary_time"|"daily_time", text:string) {
    return <label className="row">{text}
      <input type="time" value={prefs[key].slice(0,5)}
        onChange={e => e.target.value && update({[key]:e.target.value + ":00"})}/>
    </label>;
  }
  return <main className="preferences">
    <button className="back" onClick={back}><ArrowLeft/>{t("настройки","settings")}</button>
    <article className="row">
      <span className="grow">{t("язык","language")}</span>
      {(["ru","en"] as const).map(language => <button key={language}
        aria-pressed={data.language === language} onClick={() => change("set_language",{language})}>
        {language === "ru" ? "русский" : "english"}
      </button>)}
    </article>
    <article>
      {t("тема","theme")}
      <div className="palette">
        {(Object.keys(themes) as Array<keyof typeof themes>).map(theme =>
          <button key={theme} aria-pressed={theme === data.theme} onClick={() => change("set_theme",{theme})}>
            <span className="swatch" data-theme={theme}>{data.theme === theme && <Check/>}</span>
            {themes[theme][data.language === "ru" ? 0 : 1]}
          </button>)}
      </div>
    </article>
    <article>
      <label className="row">{t("сброс дел на день","daily reset")}
        <input type="time" value={data.reset_time.slice(0,5)}
          onChange={e => e.target.value && change("set_reset_time",{time:e.target.value + ":00"})}/>
      </label>
      <label><input type="checkbox" disabled={startup === undefined} checked={startup ?? false}
        onChange={e => toggle(e.target.checked)}/>{t("запускать вместе с windows","start with windows")}</label>
      {failed && <p role="alert">{t("проверьте автономную сборку mewdo","check the standalone build of mewdo")}</p>}
    </article>
    <article>
      {option("enabled", t("уведомления","notifications"))}
      {prefs.enabled && <>
        {option("deadlines",t("дедлайны и просроченные задачи","deadlines and overdue tasks"))}
        {option("events",t("события","events"))}
        {(prefs.deadlines || prefs.events) && clock("summary_time", t("время сводки","summary time"))}
        {option("daily",t("что на сегодня?","what’s on for today?"))}
        {prefs.daily && clock("daily_time",t("время напоминания","daily reminder time"))}
        {option("pause_fullscreen",t("скрывать в играх и на полном экране","mute during games and full screen"))}
      </>}
      <button onClick={async () => {
        try {await invoke("preview_reminder"); setPreviewError(false);}
        catch {setPreviewError(true);}
      }}>{t("проверить уведомление","preview notification")}</button>
      {previewError && <p role="alert">{t("не удалось показать уведомление","could not display reminder")}</p>}
    </article>
  </main>;
}

export function Shell({data, t, change, children, error}: {
  data?: Preferences; t: Translate; change: Change; children: ReactNode; error: string;
}) {
  const [settings, setSettings] = useState(false);
  const [menu, setMenu] = useState(false);
  const [windowError, setWindowError] = useState(false);
  const theme = data?.theme ?? "green";
  useEffect(() => {
    document.documentElement.lang = data?.language ?? "ru";
    if (data) void invoke("sync_tray", {english: data.language === "en", theme});
  }, [data?.language, theme]);

  async function switchView() {
    setMenu(false);
    setSettings(false);
    try {
      await invoke(widget ? "show_main" : "show_widget");
      setWindowError(false);
    } catch {
      setWindowError(true);
    }
  }

  return <div className="shell" data-theme={theme} onKeyDown={e => {
    if (e.key === "Escape") {
      if (menu) setMenu(false);
      else setSettings(false);
    }
  }}>
    <header data-tauri-drag-region>
      <span className="cat pencil" data-tauri-drag-region/>
      <div className="view" onBlur={e => {
        if (!e.currentTarget.contains(e.relatedTarget)) setMenu(false);
      }}>
        <button aria-expanded={menu} onClick={() => setMenu(!menu)}>{t("вид","view")} <ChevronDown/></button>
        {menu && <button className="popup" onClick={switchView}>
          {widget ? t("открыть полное окно","open full window") : t("показать листочек","show widget")}
        </button>}
      </div>
      <div className="grow" data-tauri-drag-region/>
      <button aria-label={t("настройки","settings")} aria-pressed={settings} disabled={!data}
        onClick={() => setSettings(!settings)}><Settings/></button>
      <button aria-label={t("свернуть","minimize")} onClick={() => widget ? win.close() : win.minimize()}><Minus/></button>
      {!widget && <button aria-label={t("развернуть","maximize")} onClick={() => win.toggleMaximize()}><Square/></button>}
      <button aria-label={t("закрыть в трей","close to tray")} onClick={() => win.close()}><X/></button>
    </header>
    {(windowError || error) && <p role="alert">{error || t("не удалось открыть окно","could not open window")}</p>}
    {settings && data && <PreferencesPage data={data} t={t} change={change} back={() => setSettings(false)}/>}
    <div className="planner" hidden={settings}>{children}</div>
    {edges.map(edge => <div key={edge} className={"resize " + edge}
      onMouseDown={e => {if (e.button === 0) void win.startResizeDragging(edge)}}/>)}
  </div>;
}
