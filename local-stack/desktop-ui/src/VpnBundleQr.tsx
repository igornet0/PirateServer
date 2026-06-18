import QRCode from "qrcode";
import { Loader2 } from "lucide-react";
import React, { useEffect, useState } from "react";
import { useI18n } from "./i18n";

export function VpnBundleQr({ text }: { text: string }) {
  const { t } = useI18n();
  const [dataUrl, setDataUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setDataUrl(null);
    setError(null);
    void QRCode.toDataURL(text, {
      width: 280,
      margin: 2,
      errorCorrectionLevel: "M",
    })
      .then((url) => {
        if (!cancelled) setDataUrl(url);
      })
      .catch(() => {
        if (!cancelled) setError(t("vpn.qrError"));
      });
    return () => {
      cancelled = true;
    };
  }, [text, t]);

  if (dataUrl) {
    return (
      <img
        src={dataUrl}
        alt={t("vpn.qrAlt")}
        className="rounded border border-border-subtle bg-white p-1"
        width={280}
        height={280}
      />
    );
  }
  if (error) {
    return <p className="text-xs text-rose-300">{error}</p>;
  }
  return (
    <div className="flex h-[280px] w-[280px] items-center justify-center rounded border border-border-subtle bg-black/30">
      <Loader2 className="h-6 w-6 animate-spin text-slate-400" />
    </div>
  );
}
