import { AlertTriangle } from 'lucide-react';
import { DEMO_NOTICE } from '../lib/constants';

interface Props {
  compact?: boolean;
}

export function DisclaimerBanner({ compact }: Props) {
  return (
    <div
      className={`flex items-start gap-3 border border-accent/30 bg-accent/10 text-sm text-accent ${
        compact ? 'rounded-lg px-3 py-2' : 'rounded-xl px-4 py-3'
      }`}
      role="alert"
    >
      <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
      <p className="leading-relaxed">{DEMO_NOTICE}</p>
    </div>
  );
}
