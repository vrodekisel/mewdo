import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { X } from "lucide-react";
import App from "./App";

type Message = { theme: string; lines: string[]; english: boolean };
const reminder = (window as Window & {mewdoReminder?: Message}).mewdoReminder;

function Reminder({message}: {message: Message}) {
  React.useEffect(() => {
    document.documentElement.lang = message.english ? "en" : "ru";
    const timer = setTimeout(() => getCurrentWindow().close(), 12000);
    return () => clearTimeout(timer);
  }, []);
  return <div className="shell reminder" data-theme={message.theme}>
    <header>
      <span className="cat pencil"/>
      <span className="grow">mewdo</span>
      <button aria-label={message.english ? "close" : "закрыть"} onClick={() => getCurrentWindow().close()}><X/></button>
    </header>
    <main>{message.lines.map((line,index) => <p key={index}>{line}</p>)}</main>
  </div>;
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {reminder ? <Reminder message={reminder}/> : <App />}
  </React.StrictMode>,
);
