-- Stealth catalog URL fields for managed proxy sessions.

ALTER TABLE grpc_proxy_session ADD COLUMN public_id TEXT;
ALTER TABLE grpc_proxy_session ADD COLUMN catalog_slug TEXT;
ALTER TABLE grpc_proxy_session ADD COLUMN catalog_item_base TEXT;

CREATE UNIQUE INDEX grpc_proxy_session_public_id_key
  ON grpc_proxy_session (public_id)
  WHERE public_id IS NOT NULL;
