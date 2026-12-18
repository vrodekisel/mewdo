import { Shell, widget, type Translate, type Preferences } from "./Shell";
import { CalendarDays, Pencil, Plus, X } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";

type Entry = { id: number; title: string; done: boolean };
type Task = Entry & {
  time: string | null; deadline: string | null; due_soon: boolean; overdue: boolean;
  expanded: boolean; percent: number;
  steps: { id: number; label: string; done: boolean }[];
};
type CalendarEvent = {
  id: number; title: string; description: string; date: string; time: string | null; reminder: number | null;
  tomorrow: boolean; past: boolean;
};
type Planner = Preferences & {
  tasks: Task[]; daily: Entry[]; events: CalendarEvent[];
  notes: { id: number; text: string }[];
  sort: string;
};
const tabs = {
  task: ["задачи","tasks","задачу","task"],
  daily: ["на день","daily","дело","daily task"],
  event: ["события","events","событие","event"],
  note: ["заметки","notes","заметку","note"]
};
type Tab = keyof typeof tabs;

function DateField({t, initial, onChange}: {
  t: Translate; initial: string; onChange?: (date:string) => void;
}) {
  const picker = useRef<HTMLInputElement>(null);
  const [value, setValue] = useState(initial.split("-").reverse().join("."));
  const hint = t("дд.мм.гггг", "dd.mm.yyyy");
  const iso = value.split(".").reverse().join("-");
  const valid = /^\d{4}-\d{2}-\d{2}$/.test(iso) && !iso.startsWith("0000")
    && Number.isFinite(Date.parse(iso)) && new Date(iso).toISOString().startsWith(iso);
  const text = useRef<HTMLInputElement>(null);
  useEffect(() => {
    text.current?.setCustomValidity(value && !valid ? t("введите дату в формате ", "enter a date as ") + hint : "");
  }, [value, valid, hint, t]);
  function update(next:string) {
    next = next.replace(/^(\d{2})(\d{2})(\d{4})$/, "$1.$2.$3");
    setValue(next);
    onChange?.(next.split(".").reverse().join("-"));
  }
  return <span className="date-field">
    <input ref={text} type="text" placeholder={hint} required={!onChange}
      aria-label={onChange ? t("дедлайн","deadline") : t("дата события","event date")}
      value={value} onChange={e => update(e.target.value)}/>
    <input type="date" ref={picker} name={onChange ? "deadline" : "date"}
      tabIndex={-1} aria-hidden="true" value={valid ? iso : ""}
      onChange={e => update(e.target.value.split("-").reverse().join("."))}/>
    <button type="button" aria-label={t("открыть календарь","open calendar")}
      onClick={() => picker.current?.showPicker()}><CalendarDays/></button>
  </span>;
}

function EventTime({event,t}: {event?:CalendarEvent; t:Translate}) {
  const [time,setTime] = useState(event?.time?.slice(0,5) ?? "");
  return <>
    <label className="row">{t("начало","start time")}
      <input type="time" name="time" value={time} onChange={e => setTime(e.target.value)}/>
    </label>
    {time && <label className="row">{t("напомнить","remind me")}
      <select name="reminder" defaultValue={event?.reminder ?? ""}>
        <option value="">{t("без напоминания","off")}</option>
        {[15,30,60].map(minutes => <option key={minutes} value={minutes}>
          {t("за "+minutes+" мин",minutes+" min before")}
        </option>)}
      </select>
    </label>}
  </>;
}

function TaskEditor({task, onSave, onCancel, busy, t}: {
  t: Translate;
  task: Task;
  onSave: (fields: Record<string, unknown>) => Promise<void>;
  onCancel: () => void;
  busy: boolean;
}) {
  const [deadline,setDeadline] = useState(task.deadline ?? "");
  const [steps, setSteps] = useState(task.steps);
  const [expanded, setExpanded] = useState(task.expanded);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const fields = new FormData(event.currentTarget);
    void onSave({
      id: task.id,
      title: fields.get("title"),
      deadline: deadline || null,
      time: fields.get("time") ? fields.get("time") + ":00" : null,
      expanded,
      steps: steps.map(({id, label}) => ({id: id > 0 ? id : null, label})),
    });
  }

  function addStep() {
    // Negative keys only exist in the draft. The planner assigns permanent IDs on save.
    const key = Math.min(0, steps[steps.length - 1]?.id ?? 0) - 1;
    setSteps([...steps, {id: key, label: "", done: false}]);
  }

  return <form onSubmit={submit}>
    <input autoFocus name="title" aria-label={t("название","title")} required pattern=".*\S.*" defaultValue={task.title}/>
    <div className="row">
      {steps.map((step, index) => <div className={expanded ? "row step" : "row"} key={step.id}>
        <input type="checkbox" checked={step.done} disabled aria-label={t("этап ","step ") + (index + 1)}/>
        {expanded && <input value={step.label} placeholder={t("название этапа","step name")}
          aria-label={t("название этапа ","step name ") + (index + 1)}
          onChange={e => setSteps(steps.map(s => s.id === step.id ? {...s, label: e.target.value} : s))}/>}
        <button type="button" aria-label={t("убрать этап ","remove step ") + (index + 1)}
          onClick={() => setSteps(steps.filter(s => s.id !== step.id))}>×</button>
      </div>)}
      <button type="button" onClick={addStep}>+ {t("этап","step")}</button>
      {steps.length > 0 && <button type="button" onClick={() => setExpanded(!expanded)}>
        {expanded ? t("свернуть","collapse") : t("подписать","label steps")}
      </button>}
    </div>
    <div className="row">{t("дедлайн","deadline")}<DateField t={t} initial={task.deadline ?? ""} onChange={setDeadline}/></div>
    {deadline && <label>{t("время","time")}<input name="time" type="time" defaultValue={task.time?.slice(0,5)}/></label>}
    <div className="row">
      <button className="primary" disabled={busy}>{t("сохранить","save")}</button>
      <button type="button" disabled={busy} onClick={onCancel}>{t("отмена","cancel")}</button>
    </div>
  </form>;
}

export default function App() {
  const [data, setData] = useState<Planner>();
  const [tab, setTab] = useState<Tab>("task");
  const [formVersion, setFormVersion] = useState(0);
  const [adding, setAdding] = useState(false);
  const [deleting, setDeleting] = useState<number>();
  const t: Translate = (ru, en) => data?.language === "en" ? en : ru;
  const noun = t(tabs[tab][2], tabs[tab][3]);
  const heading = tab === "task" ? t("название задачи","task title") : t("название","title");
  const [editing, setEditing] = useState<number>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    let latest = 0;
    async function refresh() {
      const request = ++latest;
      try {
        const result = await invoke<Planner>("read_planner");
        if (active && request === latest) setData(result);
      } catch (e) {
        if (active) setError("mewdo · " + String(e));
      }
    }
    const listeners = ["planner-clock", "planner-changed"].map(name => listen(name, refresh));
    window.addEventListener("focus", refresh);
    void refresh();
    return () => {
      active = false;
      window.removeEventListener("focus", refresh);
      listeners.forEach(listener => void listener.then(stop => stop()));
    };
  }, []);

  async function change(type: string, fields: Record<string, unknown>) {
    setError("");
    try {
      const result = await invoke<Planner>("update_planner", { change: { type, ...fields } });
      setData(result);
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    }
  }


  const isEvent = tab === "event";
  const isNote = tab === "note";

  async function save(event: FormEvent<HTMLFormElement>, id?: number) {
    event.preventDefault();
    const form = event.currentTarget;
    const fields = Object.fromEntries(new FormData(form));
    const action = id === undefined ? "add" : isEvent || isNote ? "edit" : "rename";
    setBusy(true);
    const timing = isEvent ? {
      time: fields.time ? fields.time + ":00" : null,
      reminder: fields.time && fields.reminder ? Number(fields.reminder) : null,
    } : {};
    const ok = await change(action + "_" + tab, { ...fields, ...timing, id });
    setBusy(false);
    if (ok) {
      if (id === undefined) { form.reset(); setFormVersion(v => v + 1); setAdding(false); }
      else setEditing(active => active === id ? undefined : active);
    }
  }

  function entryForm(current?: Entry | CalendarEvent | Planner['notes'][number]) {
    return <form className={current ? "" : "create"} key={tab + (current?.id ?? "new")} onSubmit={event => save(event, current?.id)}>
      {!isNote && <input autoFocus={!!current || widget} name="title" placeholder={heading} aria-label={heading} required pattern=".*\S.*"
        defaultValue={current && "title" in current ? current.title : ""}/>}
      {(isEvent || isNote) && <textarea autoFocus={isNote && (!!current || widget)} name={isNote ? "text" : "description"} required={isNote}
        aria-label={isNote ? t("заметка","note") : t("описание","description")} placeholder={isNote ? t("текст заметки","note text") : t("описание","description")}
        defaultValue={current && ("text" in current ? current.text : "description" in current ? current.description : "")}/>}
      {isEvent && <EventTime key={current?.id ?? formVersion} t={t}
        event={current && "date" in current ? current : undefined}/>}
      <div className="row">
        {isEvent && <DateField key={current?.id ?? formVersion} t={t}
          initial={current && "date" in current ? current.date : ""}/>}
        <button className="primary" aria-label={current ? t("сохранить","save") : t("добавить","add")} disabled={busy}>{current ? t("сохранить","save") : <Plus/>}</button>
        {(current || widget) && <button type="button" onClick={() => current ? setEditing(undefined) : setAdding(false)}>{t("отмена","cancel")}</button>}
      </div>
    </form>;
  }

  function actions(id: number) {
    return <div className="actions">
      <button aria-label={t("изменить","edit")} onClick={() => setEditing(id)}><Pencil/></button>
      <button aria-label={t("удалить","delete")} onClick={() => setDeleting(id)}><X/></button>
    </div>;
  }

  const empty = data && !({task:data.tasks,daily:data.daily,event:data.events,note:data.notes}[tab].length);
  const pose = tab === "note" ? "book" : tab === "event" ? "pencil" : "sleep";
  const emptyText = {
    task:t("пока задач нет","no tasks yet"), daily:t("пока дел нет","no daily tasks yet"),
    event:t("пока событий нет","no events yet"), note:t("пока заметок нет","no notes yet")
  };
  return <Shell data={data} t={t} error={error} change={change}>
    {data && <>
    <nav>{(Object.keys(tabs) as Tab[]).map(key =>
      <button key={key} aria-pressed={tab === key} onClick={() => {
        if (key === tab) return;
        setTab(key);
        setAdding(false);
        setEditing(undefined);
        setError("");
      }}>{t(tabs[key][0],tabs[key][1])}</button>
    )}</nav>
    <main key={tab}>
    {widget && !adding ? <button className="add" onClick={() => setAdding(true)}>
      <Plus/>{t("добавить ","add ")}{noun}
    </button> : entryForm()}
    {empty && !adding && <div className="empty"><div className={"cat "+pose}/>{emptyText[tab]}</div>}
    {isEvent && data.events.map(item => <article key={item.id} className={item.past ? "past" : ""}>
      {editing === item.id ? entryForm(item) : <>
      <time dateTime={item.date} className={item.tomorrow ? "urgent" : ""}>
        {item.tomorrow && t("завтра · ","tomorrow · ")}{item.date.split("-").reverse().join(".")} {item.time?.slice(0,5)}
      </time>
      <h2>{item.title}</h2>
      {item.description && <p>{item.description}</p>}
      {actions(item.id)}
      </>}
    </article>)}
    {isNote && data.notes.map(note => <article key={note.id}>{editing === note.id ? entryForm(note) : <><p>{note.text}</p>{actions(note.id)}</>}</article>)}
    {tab === "daily" && <>

      {data.daily.map(item => <article key={item.id}>
        {editing === item.id ? entryForm(item) : <>
        <label className={item.done ? "title done" : "title"}><input type="checkbox" checked={item.done}
          onChange={e => change("set_daily_done", {id:item.id, done:e.target.checked})}/>{item.title}</label>
        {actions(item.id)}
        </>}
      </article>)}
    </>}
    {tab === "task" && <>
      {!empty && <select aria-label={t("сортировка","sort")} value={data.sort} onChange={e => change("set_sort", {sort:e.target.value})}>
        <option value="newest">{t("сначала новые","newest first")}</option><option value="deadline">{t("по дедлайну","by deadline")}</option>
      </select>}
      {data.tasks.map(task => {
        const id = task.id;
        const hasLabels = task.steps.some(step => step.label.trim());
        const showLabels = task.expanded && hasLabels;
        return <article key={id}>
          {editing === id ? <TaskEditor t={t} task={task} busy={busy}
            onCancel={() => setEditing(undefined)}
            onSave={async fields => {
              setBusy(true);
              const saved = await change("edit_task", fields);
              setBusy(false);
              if (saved) setEditing(active => active === id ? undefined : active);
            }}/> : <>
            <label className={task.done ? "title done" : "title"}>
              <input type="checkbox" checked={task.done}
                onChange={e => change("set_task_done", {id, done:e.target.checked})}/>
              {task.title}
            </label>
            {task.steps.length > 0 && <div className="row steps" key={String(showLabels)}>
              {task.steps.map((step,index) => <label key={step.id} className={showLabels ? "step" : ""}>
                <input type="checkbox" aria-label={step.label || t("этап ","step ") + (index+1)} checked={step.done}
                  onChange={e => change("set_step_done", {id, step:step.id, done:e.target.checked})}/>
                {showLabels && (step.label || t("этап ","step ") + (index+1))}
              </label>)}
              {hasLabels && <button
                onClick={() => change("set_expanded", {id, expanded:!task.expanded})}>
                {task.expanded ? t("свернуть","collapse") : t("показать этапы","show steps")}
              </button>}
              {task.percent}%
            </div>}
            {task.deadline && <time dateTime={task.deadline} className={task.due_soon ? "urgent" : ""}>
              {t("до","due")} {task.deadline.split("-").reverse().join(".")} {task.time?.slice(0,5)}
            </time>}
            {actions(id)}
          </>}
        </article>;
      })}
    </>}
  </main>
    {deleting !== undefined && <dialog ref={el => {if (el && !el.open) el.showModal()}}
      onCancel={() => setDeleting(undefined)}>
      <p>{t("точно хотите удалить ","delete this ")}{noun}?</p>
      <div className="row">
        <button autoFocus onClick={() => setDeleting(undefined)}>{t("отмена","cancel")}</button>
        <button className="primary" onClick={async () => {
          setDeleting(undefined);
          await change("delete_" + tab, {id:deleting, confirmed:true});
        }}>{t("удалить","delete")}</button>
      </div>
    </dialog>}
    </>}
  </Shell>;
}
