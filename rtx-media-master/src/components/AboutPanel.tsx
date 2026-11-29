import { openUrl } from "@tauri-apps/plugin-opener";
import { Copy } from "lucide-react";
import { Badge, Button, Card, SectionTitle } from "./ui";
import appLogo from "../assets/logo.png";
import { t } from "../i18n";

type Props = {
  appVersion: string;
  licenseText: string;
  noticeText: string;
};

function AboutPanel({ appVersion, licenseText, noticeText }: Props) {
  return (
    <div className="mx-auto max-w-4xl space-y-5">
      <SectionTitle title={t("О программе")} subtitle={t("Версия, стек, автор и лицензии")} />
      <Card className="p-7">
        <div className="flex flex-col items-center gap-3 text-center">
          <img src={appLogo} alt="RTX Media Master" className="h-24 w-24 rounded-2xl object-cover shadow-[0_12px_50px_rgba(0,0,0,0.6)]" />
          <div className="text-xl font-semibold tracking-tight text-white">RTX Media Master — Novator Edition</div>
          <div className="font-mono text-xs text-emerald-400">v{appVersion}</div>
          <p className="max-w-2xl text-sm leading-relaxed text-zinc-400">
            {t("Локальная студия видео: интерполяция RIFE, сжатие, реставрация, субтитры и таймлайн. Все данные берутся из реальных процессов и файлов.")}
          </p>
        </div>
      </Card>

      <Card className="p-5">
        <SectionTitle title={t("Стек технологий")} subtitle={t("На чём собрано приложение")} />
        <div className="flex flex-wrap gap-2">
          {["Tauri 2", "Rust", "React", "TypeScript", "FFmpeg", "RIFE ncnn-vulkan", "Real-ESRGAN", "Whisper.cpp"].map((s) => (
            <Badge key={s} tone="emerald">{s}</Badge>
          ))}
        </div>
        <div className="mt-4 border-t border-white/[0.06] pt-4 text-xs text-zinc-400">
          {t("Автор")}: <span className="font-mono text-zinc-200">xzktotobro1-ui</span>
        </div>
        <div className="mt-3 flex flex-wrap gap-3 text-xs">
          <button type="button" className="text-cyan-400 hover:underline" onClick={() => void openUrl("https://github.com/xzktotobro1-ui/media-compilator-master")}>GitHub</button>
          <button type="button" className="text-cyan-400 hover:underline" onClick={() => void openUrl("https://github.com/xzktotobro1-ui/media-compilator-master/releases")}>{t("Релизы")}</button>
          <button type="button" className="text-cyan-400 hover:underline" onClick={() => void openUrl("https://github.com/xzktotobro1-ui/media-compilator-master/issues")}>Issues</button>
          <button type="button" className="text-cyan-400 hover:underline" onClick={() => void openUrl("https://github.com/xzktotobro1-ui/media-compilator-master/blob/main/CHANGELOG.md")}>CHANGELOG</button>
        </div>
      </Card>

      <Card className="p-5">
        <SectionTitle
          title="MIT License"
          subtitle="LICENSE"
          right={<Button size="sm" variant="ghost" onClick={() => void navigator.clipboard.writeText(licenseText)}><Copy size={13} />{t("Копировать")}</Button>}
        />
        <pre className="max-h-72 overflow-auto whitespace-pre-wrap rounded-xl bg-black/40 p-3 font-mono text-[10px] leading-relaxed text-zinc-400">{licenseText || t("Загрузка…")}</pre>
      </Card>

      <Card className="p-5">
        <SectionTitle title={t("Лицензии сторонних компонентов")} subtitle="NOTICE.md" />
        <pre className="max-h-72 overflow-auto whitespace-pre-wrap rounded-xl bg-black/40 p-3 font-mono text-[10px] leading-relaxed text-zinc-400">{noticeText || t("Загрузка…")}</pre>
      </Card>
    </div>
  );
}

export default AboutPanel;
