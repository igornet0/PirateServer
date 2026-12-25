-- Digital ownership marketplace core
-- Product → Edition → License → Order → Ownership → Resale → Royalty
-- MemoryBuy canvases are a product_type specialization.

-- ---------------------------------------------------------------------------
-- Roles & creators
-- ---------------------------------------------------------------------------

INSERT INTO roles (name) VALUES ('creator')
ON CONFLICT (name) DO NOTHING;

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS is_creator BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS bio TEXT,
    ADD COLUMN IF NOT EXISTS avatar_url VARCHAR(512),
    ADD COLUMN IF NOT EXISTS wallet_address VARCHAR(128);

CREATE INDEX IF NOT EXISTS idx_users_is_creator ON users(is_creator) WHERE is_creator = TRUE;

-- ---------------------------------------------------------------------------
-- Categories: MVP niches
-- ---------------------------------------------------------------------------

ALTER TABLE categories
    ADD COLUMN IF NOT EXISTS kind VARCHAR(50) NOT NULL DEFAULT 'digital'
        CHECK (kind IN ('digital', 'canvas', 'collection'));

INSERT INTO categories (id, name, slug, description, kind) VALUES
    ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa101', 'Graphics', 'graphics',
     'Icons, illustrations, SVG, UI kits', 'digital'),
    ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa102', '3D', '3d',
     'Models, materials, scenes', 'digital'),
    ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa103', 'Code', 'code',
     'Libraries, templates, components', 'digital'),
    ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa104', 'AI', 'ai',
     'LoRA, workflows, prompts, models', 'digital'),
    ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa105', 'MemoryBuy', 'memorybuy',
     'Digital canvas ownership', 'canvas')
ON CONFLICT (slug) DO NOTHING;

-- ---------------------------------------------------------------------------
-- Platform economy defaults (bps = basis points, 10000 = 100%)
-- Primary: marketplace 10% / creator 90%
-- Secondary: marketplace 5% / creator royalty 5% / seller 90%
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS marketplace_settings (
    id SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    primary_fee_bps INTEGER NOT NULL DEFAULT 1000
        CHECK (primary_fee_bps >= 0 AND primary_fee_bps <= 10000),
    secondary_fee_bps INTEGER NOT NULL DEFAULT 500
        CHECK (secondary_fee_bps >= 0 AND secondary_fee_bps <= 10000),
    default_creator_royalty_bps INTEGER NOT NULL DEFAULT 500
        CHECK (default_creator_royalty_bps >= 0 AND default_creator_royalty_bps <= 10000),
    download_url_ttl_seconds INTEGER NOT NULL DEFAULT 300,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO marketplace_settings (id) VALUES (1)
ON CONFLICT (id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- Products: digital catalog listing (not a physical SKU)
-- ---------------------------------------------------------------------------

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS creator_id UUID REFERENCES users(id) ON DELETE RESTRICT,
    ADD COLUMN IF NOT EXISTS product_type VARCHAR(50) NOT NULL DEFAULT 'digital_asset'
        CHECK (product_type IN ('digital_asset', 'canvas', 'collection', 'bundle')),
    ADD COLUMN IF NOT EXISTS status VARCHAR(50) NOT NULL DEFAULT 'published'
        CHECK (status IN ('draft', 'published', 'archived')),
    ADD COLUMN IF NOT EXISTS version VARCHAR(50) NOT NULL DEFAULT '1.0.0',
    ADD COLUMN IF NOT EXISTS total_size_bytes BIGINT NOT NULL DEFAULT 0 CHECK (total_size_bytes >= 0),
    ADD COLUMN IF NOT EXISTS sales_count INTEGER NOT NULL DEFAULT 0 CHECK (sales_count >= 0),
    ADD COLUMN IF NOT EXISTS download_count INTEGER NOT NULL DEFAULT 0 CHECK (download_count >= 0),
    ADD COLUMN IF NOT EXISTS view_count INTEGER NOT NULL DEFAULT 0 CHECK (view_count >= 0),
    ADD COLUMN IF NOT EXISTS like_count INTEGER NOT NULL DEFAULT 0 CHECK (like_count >= 0),
    ADD COLUMN IF NOT EXISTS secondary_royalty_bps INTEGER NOT NULL DEFAULT 500
        CHECK (secondary_royalty_bps >= 0 AND secondary_royalty_bps <= 10000),
    ADD COLUMN IF NOT EXISTS transferable BOOLEAN NOT NULL DEFAULT TRUE;

-- Legacy `stock` remains as soft availability hint for old demo UI.
-- Real supply lives on editions.

CREATE INDEX IF NOT EXISTS idx_products_creator_id ON products(creator_id);
CREATE INDEX IF NOT EXISTS idx_products_product_type ON products(product_type);
CREATE INDEX IF NOT EXISTS idx_products_status ON products(status);

CREATE TABLE IF NOT EXISTS product_tags (
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    tag VARCHAR(64) NOT NULL,
    PRIMARY KEY (product_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_product_tags_tag ON product_tags(tag);

-- Deliverable / preview files (never expose raw storage keys to clients)
CREATE TABLE IF NOT EXISTS product_files (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    kind VARCHAR(50) NOT NULL DEFAULT 'deliverable'
        CHECK (kind IN ('preview', 'deliverable', 'documentation', 'license')),
    storage_key VARCHAR(1024) NOT NULL,
    filename VARCHAR(512) NOT NULL,
    mime_type VARCHAR(128),
    size_bytes BIGINT NOT NULL DEFAULT 0 CHECK (size_bytes >= 0),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_product_files_product_id ON product_files(product_id);

-- ---------------------------------------------------------------------------
-- Editions: unlimited / limited / 1of1 supply model
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS editions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    name VARCHAR(255) NOT NULL DEFAULT 'Standard',
    edition_type VARCHAR(50) NOT NULL DEFAULT 'unlimited'
        CHECK (edition_type IN ('unlimited', 'limited', 'one_of_one')),
    max_supply INTEGER CHECK (max_supply IS NULL OR max_supply > 0),
    sold_count INTEGER NOT NULL DEFAULT 0 CHECK (sold_count >= 0),
    primary_price DECIMAL(18, 6) NOT NULL CHECK (primary_price >= 0),
    currency VARCHAR(16) NOT NULL DEFAULT 'USD'
        CHECK (currency IN ('USD', 'TON')),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT editions_supply_matches_type CHECK (
        (edition_type = 'unlimited' AND max_supply IS NULL)
        OR (edition_type = 'limited' AND max_supply IS NOT NULL)
        OR (edition_type = 'one_of_one' AND max_supply = 1)
    ),
    CONSTRAINT editions_sold_within_supply CHECK (
        max_supply IS NULL OR sold_count <= max_supply
    )
);

CREATE INDEX IF NOT EXISTS idx_editions_product_id ON editions(product_id);
CREATE INDEX IF NOT EXISTS idx_editions_active ON editions(product_id, is_active)
    WHERE is_active = TRUE;

-- ---------------------------------------------------------------------------
-- License tiers: Personal / Commercial / Extended (priced per edition)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS license_tiers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    edition_id UUID NOT NULL REFERENCES editions(id) ON DELETE CASCADE,
    code VARCHAR(50) NOT NULL
        CHECK (code IN ('personal', 'commercial', 'extended', 'exclusive')),
    name VARCHAR(255) NOT NULL,
    description TEXT,
    price DECIMAL(18, 6) NOT NULL CHECK (price >= 0),
    currency VARCHAR(16) NOT NULL DEFAULT 'USD'
        CHECK (currency IN ('USD', 'TON')),
    transferable BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (edition_id, code)
);

CREATE INDEX IF NOT EXISTS idx_license_tiers_edition_id ON license_tiers(edition_id);

-- ---------------------------------------------------------------------------
-- Orders: primary + secondary market
-- ---------------------------------------------------------------------------

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS order_kind VARCHAR(50) NOT NULL DEFAULT 'primary'
        CHECK (order_kind IN ('primary', 'secondary')),
    ADD COLUMN IF NOT EXISTS currency VARCHAR(16) NOT NULL DEFAULT 'USD'
        CHECK (currency IN ('USD', 'TON')),
    ADD COLUMN IF NOT EXISTS marketplace_fee DECIMAL(18, 6) NOT NULL DEFAULT 0
        CHECK (marketplace_fee >= 0),
    ADD COLUMN IF NOT EXISTS creator_royalty DECIMAL(18, 6) NOT NULL DEFAULT 0
        CHECK (creator_royalty >= 0),
    ADD COLUMN IF NOT EXISTS seller_proceeds DECIMAL(18, 6) NOT NULL DEFAULT 0
        CHECK (seller_proceeds >= 0),
    ADD COLUMN IF NOT EXISTS payment_ref VARCHAR(255);

-- shipping_address stays nullable-ish via empty string for digital checkout compat

ALTER TABLE order_items
    ADD COLUMN IF NOT EXISTS edition_id UUID REFERENCES editions(id) ON DELETE RESTRICT,
    ADD COLUMN IF NOT EXISTS license_tier_id UUID REFERENCES license_tiers(id) ON DELETE RESTRICT,
    ADD COLUMN IF NOT EXISTS resale_listing_id UUID,
    ADD COLUMN IF NOT EXISTS marketplace_fee DECIMAL(18, 6) NOT NULL DEFAULT 0
        CHECK (marketplace_fee >= 0),
    ADD COLUMN IF NOT EXISTS creator_royalty DECIMAL(18, 6) NOT NULL DEFAULT 0
        CHECK (creator_royalty >= 0),
    ADD COLUMN IF NOT EXISTS seller_proceeds DECIMAL(18, 6) NOT NULL DEFAULT 0
        CHECK (seller_proceeds >= 0),
    ADD COLUMN IF NOT EXISTS seller_id UUID REFERENCES users(id) ON DELETE RESTRICT;

-- ---------------------------------------------------------------------------
-- Ownership ledger: the digital object a user holds
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS ownerships (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    edition_id UUID NOT NULL REFERENCES editions(id) ON DELETE RESTRICT,
    license_tier_id UUID NOT NULL REFERENCES license_tiers(id) ON DELETE RESTRICT,
    owner_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    serial_number INTEGER CHECK (serial_number IS NULL OR serial_number > 0),
    acquired_via VARCHAR(50) NOT NULL
        CHECK (acquired_via IN ('primary', 'secondary', 'gift', 'mint')),
    order_item_id UUID REFERENCES order_items(id) ON DELETE SET NULL,
    status VARCHAR(50) NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'listed', 'transferred', 'revoked')),
    transferable BOOLEAN NOT NULL DEFAULT TRUE,
    acquired_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_ownerships_edition_serial
    ON ownerships(edition_id, serial_number)
    WHERE serial_number IS NOT NULL AND status IN ('active', 'listed');

CREATE INDEX IF NOT EXISTS idx_ownerships_owner_id ON ownerships(owner_id);
CREATE INDEX IF NOT EXISTS idx_ownerships_product_id ON ownerships(product_id);
CREATE INDEX IF NOT EXISTS idx_ownerships_status ON ownerships(status);

-- ---------------------------------------------------------------------------
-- Secondary market listings
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS resale_listings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ownership_id UUID NOT NULL REFERENCES ownerships(id) ON DELETE RESTRICT,
    seller_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    price DECIMAL(18, 6) NOT NULL CHECK (price >= 0),
    currency VARCHAR(16) NOT NULL DEFAULT 'USD'
        CHECK (currency IN ('USD', 'TON')),
    status VARCHAR(50) NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'sold', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    sold_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_resale_listings_active_ownership
    ON resale_listings(ownership_id)
    WHERE status = 'active';

CREATE INDEX IF NOT EXISTS idx_resale_listings_status ON resale_listings(status);
CREATE INDEX IF NOT EXISTS idx_resale_listings_seller_id ON resale_listings(seller_id);

-- Back-fill FK after table exists
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.table_constraints
        WHERE constraint_name = 'order_items_resale_listing_id_fkey'
    ) THEN
        ALTER TABLE order_items
            ADD CONSTRAINT order_items_resale_listing_id_fkey
            FOREIGN KEY (resale_listing_id) REFERENCES resale_listings(id) ON DELETE SET NULL;
    END IF;
END $$;

-- ---------------------------------------------------------------------------
-- Ledger: creator balance, royalties, fees, withdrawals
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS ledger_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    entry_type VARCHAR(50) NOT NULL
        CHECK (entry_type IN (
            'primary_sale', 'secondary_sale', 'creator_royalty',
            'marketplace_fee', 'withdrawal', 'adjustment'
        )),
    amount DECIMAL(18, 6) NOT NULL,
    currency VARCHAR(16) NOT NULL DEFAULT 'USD'
        CHECK (currency IN ('USD', 'TON')),
    order_id UUID REFERENCES orders(id) ON DELETE SET NULL,
    ownership_id UUID REFERENCES ownerships(id) ON DELETE SET NULL,
    description TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_ledger_entries_user_id ON ledger_entries(user_id);
CREATE INDEX IF NOT EXISTS idx_ledger_entries_created_at ON ledger_entries(created_at DESC);

-- ---------------------------------------------------------------------------
-- MemoryBuy: digital canvas as product specialization
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS canvases (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL UNIQUE REFERENCES products(id) ON DELETE CASCADE,
    title VARCHAR(255) NOT NULL,
    rows INTEGER NOT NULL CHECK (rows > 0 AND rows <= 256),
    cols INTEGER NOT NULL CHECK (cols > 0 AND cols <= 256),
    cell_price DECIMAL(18, 6) NOT NULL CHECK (cell_price >= 0),
    currency VARCHAR(16) NOT NULL DEFAULT 'TON'
        CHECK (currency IN ('USD', 'TON')),
    status VARCHAR(50) NOT NULL DEFAULT 'active'
        CHECK (status IN ('draft', 'active', 'closed')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS canvas_cells (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    canvas_id UUID NOT NULL REFERENCES canvases(id) ON DELETE CASCADE,
    row_index INTEGER NOT NULL CHECK (row_index >= 0),
    col_index INTEGER NOT NULL CHECK (col_index >= 0),
    ownership_id UUID REFERENCES ownerships(id) ON DELETE SET NULL,
    image_storage_key VARCHAR(1024),
    image_url VARCHAR(512),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (canvas_id, row_index, col_index)
);

CREATE INDEX IF NOT EXISTS idx_canvas_cells_canvas_id ON canvas_cells(canvas_id);
CREATE INDEX IF NOT EXISTS idx_canvas_cells_ownership_id ON canvas_cells(ownership_id)
    WHERE ownership_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Backfill: one unlimited edition + personal license for existing products
-- ---------------------------------------------------------------------------

INSERT INTO editions (id, product_id, name, edition_type, max_supply, sold_count, primary_price, currency)
SELECT
    gen_random_uuid(),
    p.id,
    'Standard',
    'unlimited',
    NULL,
    0,
    p.price,
    'USD'
FROM products p
WHERE NOT EXISTS (SELECT 1 FROM editions e WHERE e.product_id = p.id);

INSERT INTO license_tiers (edition_id, code, name, description, price, currency, transferable, sort_order)
SELECT
    e.id,
    'personal',
    'Personal',
    'Personal use license',
    e.primary_price,
    e.currency,
    TRUE,
    0
FROM editions e
WHERE NOT EXISTS (
    SELECT 1 FROM license_tiers lt WHERE lt.edition_id = e.id AND lt.code = 'personal'
);
