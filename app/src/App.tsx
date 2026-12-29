import { useTranslation } from "react-i18next";

export function App() {
  const { t } = useTranslation();
  return (
    <>
      <header className="title-bar" data-tauri-drag-region />
      <main aria-label={t("app.name")} />
    </>
  );
}
