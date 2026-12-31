import { Button, Menu } from "@islnd/glass";
import type { Preset } from "@islnd/ui";
import { Question } from "@phosphor-icons/react/dist/csr/Question";
import { useCallback, useEffect, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import type { App as SiteApp } from "./bindings";
import { AppGrid } from "./grid/AppGrid";
import type { MenuPlace } from "./grid/AppItem";
import { FirstLaunch } from "./grid/FirstLaunch";
import { LoadFailure } from "./grid/LoadFailure";
import { Waiting } from "./grid/Waiting";
import { useFocusReturn } from "./hooks/useFocusReturn";
import { useHelpMenu } from "./hooks/useHelpMenu";
import { useLibrary } from "./hooks/useLibrary";
import { useOpening } from "./hooks/useOpening";
import { useRedraw } from "./hooks/useRedraw";
import { useUpdate } from "./hooks/useUpdate";
import { useWantedSettings } from "./hooks/useWantedSettings";
import { canRepair, hasSettings, keepsFromOpening, problemOf } from "./problems";
import { AppSheet } from "./sheets/app/AppSheet";
import { DeleteSheet } from "./sheets/DeleteSheet";
import { HelpSheet } from "./sheets/HelpSheet";
import { LeftoverSheet } from "./sheets/LeftoverSheet";
import { ProblemSheet } from "./sheets/ProblemSheet";
import { UpdateSheet } from "./sheets/UpdateSheet";

/** What covers the grid. Only one thing does at a time, and the help can open on top of it. */
type Cover =
  | { kind: "menu"; id: string; place: MenuPlace }
  | { kind: "new"; preset: Preset | null }
  /** `isVisit`: asked for in the app's own menu bar, so that is where the person goes back to. */
  | { kind: "settings" | "problem" | "delete"; id: string; isVisit?: boolean }
  | { kind: "leftovers"; name: string; paths: string[] };

/** A file that is dropped where nothing takes it must not replace the page. */
function refuseFiles(event: DragEvent) {
  if (!event.dataTransfer.types.includes("Files")) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = "none";
}

/** A Return that is still held was meant for what had focus before. */
function ignoreHeldReturn(event: KeyboardEvent) {
  if (event.key === "Enter" && event.repeat) event.preventDefault();
}

function keepPageMenuAway(event: MouseEvent) {
  if (!(event.target as Element).closest("input, textarea")) event.preventDefault();
}

export function App() {
  const { t } = useTranslation();
  const { library, failure, refresh, remove } = useLibrary();
  const { openings, open, forget } = useOpening(library?.apps, refresh);
  useRedraw(library, refresh);
  const [cover, setCover] = useState<Cover | null>(null);
  const [isHelpOpen, setHelpOpen] = useState(false);
  const holds = useRef(false);
  const [isUpdating, setUpdating] = useState(false);
  const { remember, rememberFocused, sendTo } = useFocusReturn(cover !== null || isHelpOpen || isUpdating);
  const close = useCallback(() => setCover(null), []);
  // What was chosen in the menu may cover the grid by now.
  const closeMenu = useCallback(() => setCover((now) => (now?.kind === "menu" ? null : now)), []);

  useHelpMenu(
    useCallback(() => {
      rememberFocused();
      closeMenu();
      setHelpOpen(true);
    }, [rememberFocused, closeMenu]),
  );

  const showUpdate = useCallback(
    (isShown: boolean) => {
      if (isShown) rememberFocused();
      closeMenu();
      setUpdating(isShown);
    },
    [rememberFocused, closeMenu],
  );
  const update = useUpdate({ isFree: !cover && !isHelpOpen, holds, show: showUpdate });

  const [visit, setVisit] = useState<string | null>(null);
  useWantedSettings(setVisit);
  useEffect(() => {
    if (visit === null || !library) return;
    setVisit(null);
    const app = library.apps.find(({ id }) => id === visit);
    const isFree = !cover || cover.kind === "menu" || ((cover.kind === "new" || cover.kind === "settings") && !holds.current);
    if (!app || !isFree || isUpdating) return;
    sendTo(app.id);
    setHelpOpen(false);
    setCover({ kind: hasSettings(app) ? "settings" : "problem", id: app.id, isVisit: true });
  }, [visit, library, cover, isUpdating, sendTo]);

  function pressHelp({ currentTarget }: MouseEvent<HTMLElement>) {
    remember(currentTarget);
    setHelpOpen(true);
  }

  const show = (from: HTMLElement, next: Cover) => {
    remember(from);
    setCover(next);
  };
  const showNew = (from: HTMLElement, preset?: Preset) => show(from, { kind: "new", preset: preset ?? null });

  function press(app: SiteApp, from: HTMLElement) {
    if (keepsFromOpening(app)) show(from, { kind: "problem", id: app.id });
    else void open(app.id);
  }

  const apps = library?.apps ?? [];
  const nameOf = (app: SiteApp) => app.name ?? t("grid.unnamed");
  const waiting = apps.filter((app) => app.waitingForUpdate).length;
  const slow = apps.filter((app) => openings[app.id]?.step === "slow");
  const covered = cover && "id" in cover ? apps.find((app) => app.id === cover.id) : undefined;
  const problem = covered ? problemOf(covered) : null;
  const iconSet = library?.iconSet ?? "default";
  const blockLists = library?.blockLists ?? { updated: null, failing: false };

  if (cover && "id" in cover && (!covered || (cover.kind === "problem" && !problem))) setCover(null);

  function finishDelete(app: SiteApp, paths: string[]) {
    remove(app.id);
    setCover(paths.length > 0 ? { kind: "leftovers", name: nameOf(app), paths } : null);
    void refresh();
  }

  function finishNew(id: string) {
    sendTo(id);
    close();
  }

  function finishSettings(id: string, hasQuit: boolean) {
    const isVisit = cover?.kind === "settings" && cover.isVisit;
    close();
    if (isVisit && hasQuit) void open(id);
  }

  function entriesFor(app: SiteApp) {
    const { id } = app;
    const entry = (kind: "settings" | "problem" | "delete", label: string) => ({
      label,
      run: () => setCover({ kind, id }),
    });
    const openEntry = {
      label: t("menu.open"),
      run: () => {
        close();
        void open(id);
      },
    };
    return [
      ...(keepsFromOpening(app) ? [] : [openEntry]),
      ...(problem && canRepair(problem) ? [entry("problem", t("menu.repair"))] : []),
      ...(hasSettings(app) ? [entry("settings", t("menu.settings"))] : []),
      // An app from a newer islnd only says why it has no settings, and isn't offered for deletion.
      ...(problem === "newer"
        ? [entry("problem", t("menu.settings"))]
        : [{ ...entry("delete", t("menu.delete")), isDelete: true }]),
    ];
  }

  return (
    <div
      className="window"
      onKeyDownCapture={ignoreHeldReturn}
      onContextMenu={keepPageMenuAway}
      onDragOver={refuseFiles}
      onDrop={refuseFiles}
    >
      <header className="title-bar" data-tauri-drag-region>
        <span>{t("app.name")}</span>
        <Button isSmall className="help-button" aria-label={t("help.title")} title={t("help.title")} onClick={pressHelp}>
          <Question aria-hidden />
        </Button>
      </header>
      <main className="view">
        {library && (
          <div className="page">
            {apps.length > 0 ? (
              <AppGrid
                library={library}
                openings={openings}
                menuFor={cover?.kind === "menu" ? cover.id : null}
                onPress={press}
                onMenu={(app, from, place) => show(from, { kind: "menu", id: app.id, place })}
                onDismiss={(app) => forget(app.id)}
                onNew={showNew}
              />
            ) : (
              <FirstLaunch onNew={showNew} />
            )}
            {waiting > 0 && <p className="waiting">{t("updates.waiting", { count: waiting })}</p>}
          </div>
        )}
        {!library && !failure && <Waiting />}
        {!library && failure && <LoadFailure failure={failure} onRetry={refresh} />}
      </main>
      <p className="for-screen-readers" role="status">
        {slow.map((app) => t("grid.openingApp", { name: nameOf(app) })).join(" ")}
      </p>

      <Menu
        menu={
          cover?.kind === "menu" && covered
            ? { ...cover.place, label: t("grid.options", { name: nameOf(covered) }), entries: entriesFor(covered) }
            : null
        }
        onClose={closeMenu}
      />
      {cover?.kind === "new" && (
        <AppSheet
          app={null}
          preset={cover.preset}
          iconSet={iconSet}
          blockLists={blockLists}
          refresh={refresh}
          holds={holds}
          onDone={finishNew}
          onDeleted={finishDelete}
          onClose={close}
        />
      )}
      {cover?.kind === "settings" && covered && (
        <AppSheet
          key={covered.id}
          app={covered}
          preset={null}
          iconSet={iconSet}
          blockLists={blockLists}
          refresh={refresh}
          holds={holds}
          onDone={finishSettings}
          onDeleted={finishDelete}
          onClose={(hasQuit) => finishSettings(covered.id, hasQuit)}
        />
      )}
      {cover?.kind === "problem" && covered && problem && (
        <ProblemSheet
          app={covered}
          problem={problem}
          iconSet={iconSet}
          refresh={refresh}
          onDelete={() => setCover({ kind: "delete", id: covered.id })}
          onClose={close}
        />
      )}
      {cover?.kind === "delete" && covered && (
        <DeleteSheet
          app={covered}
          iconSet={iconSet}
          refresh={refresh}
          onDeleted={(paths) => finishDelete(covered, paths)}
          onClose={close}
        />
      )}
      {cover?.kind === "leftovers" && <LeftoverSheet name={cover.name} paths={cover.paths} onClose={close} />}
      {isUpdating && update.state && <UpdateSheet state={update.state} work={update} />}
      {isHelpOpen && <HelpSheet onClose={() => setHelpOpen(false)} />}
    </div>
  );
}
