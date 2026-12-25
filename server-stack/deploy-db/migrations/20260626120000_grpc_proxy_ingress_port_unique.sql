-- One active ingress session per TCP listen port (sing-box cannot bind the same port twice).
CREATE UNIQUE INDEX IF NOT EXISTS idx_grpc_proxy_ingress_tcp_port_active
ON grpc_proxy_session (ingress_listen_port)
WHERE revoked = FALSE AND ingress_protocol IS NOT NULL;
