-- Extend stale calendar expires_at for sessions that use never_expires or active-time limits.
UPDATE grpc_proxy_session
SET expires_at = datetime('now', '+36500 days')
WHERE expires_at < datetime('now')
  AND revoked = 0
  AND (
    policy_json LIKE '%"never_expires":true%'
    OR policy_json LIKE '%"never_expires": true%'
    OR policy_json LIKE '%"limit_duration_by_active_time":true%'
    OR policy_json LIKE '%"limit_duration_by_active_time": true%'
  );
