type ConnectionStatusPillProps = {
  connected: boolean;
  statusLabel: string;
  timeLabel?: string | null;
  timeWarn?: boolean;
};

function FrostShieldIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      className="connection-status__icon-svg"
      aria-hidden
    >
      <path
        d="M12 2.5 14.2 8l5.8 1.2-4.2 3.8 1.1 5.7L12 16.8 7.1 18.7l1.1-5.7L4 9.2 9.8 8 12 2.5Z"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path
        d="M12 6.5v11M9 9.5l6 5M15 9.5l-6 5"
        stroke="currentColor"
        strokeWidth="1.1"
        strokeLinecap="round"
        opacity="0.55"
      />
    </svg>
  );
}

function ActiveShieldIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      className="connection-status__icon-svg"
      aria-hidden
    >
      <path
        d="M12 2.8 18.5 5.5V11c0 4.2-2.8 7.4-6.5 9.5C8.3 18.4 5.5 15.2 5.5 11V5.5L12 2.8Z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <path
        d="M9.2 11.8 11 13.6l3.8-3.9"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function SignalWaves() {
  return (
    <svg
      viewBox="0 0 32 16"
      fill="none"
      className="connection-status__waves"
      aria-hidden
    >
      <path
        className="connection-status__wave connection-status__wave--1"
        d="M2 8c2-4 4-4 6 0s4 4 6 0 4-4 6 0"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
      <path
        className="connection-status__wave connection-status__wave--2"
        d="M0 8c3-6 5-6 8 0s5 6 8 0 5-6 8 0"
        stroke="currentColor"
        strokeWidth="1.1"
        strokeLinecap="round"
        opacity="0.45"
      />
    </svg>
  );
}

export function ConnectionStatusPill({
  connected,
  statusLabel,
  timeLabel,
  timeWarn,
}: ConnectionStatusPillProps) {
  return (
    <div
      className={`connection-status ${connected ? "connection-status--active" : "connection-status--idle"}`}
      role="status"
      aria-live="polite"
    >
      {connected ? (
        <>
          <span className="connection-status__glow connection-status__glow--left" />
          <span className="connection-status__glow connection-status__glow--right" />
        </>
      ) : (
        <span className="connection-status__frost" aria-hidden />
      )}

      <span className="connection-status__icon-wrap">
        {connected ? <ActiveShieldIcon /> : <FrostShieldIcon />}
      </span>

      <span className="connection-status__text">
        <span className="connection-status__label">{statusLabel}</span>
        {timeLabel ? (
          <span
            className={`connection-status__time ${timeWarn ? "connection-status__time--warn" : ""}`}
          >
            {timeLabel}
          </span>
        ) : null}
      </span>

      {connected ? <SignalWaves /> : null}
    </div>
  );
}
