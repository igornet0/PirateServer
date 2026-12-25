-- Sample digital goods + MemoryBuy canvas for marketplace MVP

-- Mark demo admin as creator
UPDATE users
SET is_creator = TRUE,
    bio = 'Platform demo creator'
WHERE email = 'admin@tgmarket.demo';

-- Digital products
INSERT INTO products (
    id, name, slug, description, price, category_id, stock,
    rating, review_count, featured, trending, is_new,
    creator_id, product_type, status, version, total_size_bytes,
    sales_count, secondary_royalty_bps, transferable
) VALUES
(
    'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101',
    'Cyberpunk UI Kit',
    'cyberpunk-ui-kit',
    '180 UI components for Figma. Includes SVG, PNG exports and documentation.',
    12.00,
    'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa101',
    100,
    4.9, 0, TRUE, TRUE, TRUE,
    '22222222-2222-2222-2222-222222222201',
    'digital_asset', 'published', '1.0.0', 52428800,
    0, 500, TRUE
),
(
    'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb102',
    'Neon Mech 3D Pack',
    'neon-mech-3d-pack',
    'Low-poly mech models with PBR materials. Blender + glTF.',
    29.00,
    'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa102',
    50,
    4.7, 0, TRUE, FALSE, TRUE,
    '22222222-2222-2222-2222-222222222201',
    'digital_asset', 'published', '1.2.0', 120586240,
    0, 500, TRUE
),
(
    'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb103',
    'React Dashboard Starter',
    'react-dashboard-starter',
    'Production-ready React + TypeScript dashboard template with auth and charts.',
    25.00,
    'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa103',
    999,
    4.8, 0, TRUE, TRUE, FALSE,
    '22222222-2222-2222-2222-222222222201',
    'digital_asset', 'published', '2.1.0', 8388608,
    0, 500, TRUE
),
(
    'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb104',
    'Portrait LoRA Pack',
    'portrait-lora-pack',
    'Fine-tuned portrait LoRA models and sample workflows for Stable Diffusion.',
    18.00,
    'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa104',
    200,
    4.6, 0, FALSE, TRUE, TRUE,
    '22222222-2222-2222-2222-222222222201',
    'digital_asset', 'published', '1.0.0', 214748364,
    0, 500, TRUE
),
(
    'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb105',
    'MemoryBuy Canvas #1',
    'memorybuy-canvas-1',
    'Own a square on the collective digital canvas. Limited cells, transferable ownership.',
    1.00,
    'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaa105',
    100,
    5.0, 0, TRUE, TRUE, TRUE,
    '22222222-2222-2222-2222-222222222201',
    'canvas', 'published', '1.0.0', 0,
    0, 500, TRUE
)
ON CONFLICT (slug) DO NOTHING;

INSERT INTO product_images (product_id, url, is_primary, sort_order) VALUES
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'https://images.unsplash.com/photo-1550745165-9bc8b37597c0?w=800', TRUE, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb102', 'https://images.unsplash.com/photo-1618005182384-a83a8bd57fbe?w=800', TRUE, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb103', 'https://images.unsplash.com/photo-1555066931-4365d14bab8c?w=800', TRUE, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb104', 'https://images.unsplash.com/photo-1677442136019-21780ecad995?w=800', TRUE, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb105', 'https://images.unsplash.com/photo-1618005198919-d3d4b5a92ead?w=800', TRUE, 0);

INSERT INTO product_tags (product_id, tag) VALUES
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'ui'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'figma'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'cyberpunk'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb102', '3d'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb102', 'blender'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb103', 'react'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb103', 'typescript'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb104', 'lora'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb104', 'ai'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb105', 'canvas'),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb105', 'memorybuy')
ON CONFLICT DO NOTHING;

-- Limited edition for UI kit (100 copies) + license tiers
INSERT INTO editions (id, product_id, name, edition_type, max_supply, sold_count, primary_price, currency)
VALUES
    ('cccccccc-cccc-cccc-cccc-ccccccccc101', 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101',
     'Limited Run', 'limited', 100, 0, 12.00, 'USD'),
    ('cccccccc-cccc-cccc-cccc-ccccccccc102', 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb102',
     'Standard', 'unlimited', NULL, 0, 29.00, 'USD'),
    ('cccccccc-cccc-cccc-cccc-ccccccccc103', 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb103',
     'Standard', 'unlimited', NULL, 0, 25.00, 'USD'),
    ('cccccccc-cccc-cccc-cccc-ccccccccc104', 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb104',
     'Standard', 'unlimited', NULL, 0, 18.00, 'USD'),
    ('cccccccc-cccc-cccc-cccc-ccccccccc105', 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb105',
     'Canvas Cells', 'limited', 100, 0, 1.00, 'TON')
ON CONFLICT (id) DO NOTHING;

INSERT INTO license_tiers (edition_id, code, name, description, price, currency, transferable, sort_order) VALUES
    ('cccccccc-cccc-cccc-cccc-ccccccccc101', 'personal', 'Personal', 'Personal projects only', 5.00, 'USD', TRUE, 0),
    ('cccccccc-cccc-cccc-cccc-ccccccccc101', 'commercial', 'Commercial', 'Commercial use', 12.00, 'USD', TRUE, 1),
    ('cccccccc-cccc-cccc-cccc-ccccccccc101', 'extended', 'Extended', 'Resale and white-label rights', 100.00, 'USD', TRUE, 2),
    ('cccccccc-cccc-cccc-cccc-ccccccccc102', 'personal', 'Personal', 'Personal projects only', 29.00, 'USD', TRUE, 0),
    ('cccccccc-cccc-cccc-cccc-ccccccccc103', 'personal', 'Personal', 'Personal projects only', 25.00, 'USD', TRUE, 0),
    ('cccccccc-cccc-cccc-cccc-ccccccccc103', 'commercial', 'Commercial', 'Commercial products and SaaS', 49.00, 'USD', TRUE, 1),
    ('cccccccc-cccc-cccc-cccc-ccccccccc104', 'personal', 'Personal', 'Personal / research use', 18.00, 'USD', TRUE, 0),
    ('cccccccc-cccc-cccc-cccc-ccccccccc105', 'exclusive', 'Cell Ownership', 'Exclusive ownership of one canvas cell', 1.00, 'TON', TRUE, 0)
ON CONFLICT (edition_id, code) DO NOTHING;

INSERT INTO product_files (product_id, kind, storage_key, filename, mime_type, size_bytes, sort_order) VALUES
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'deliverable', 'products/cyberpunk-ui/archive.zip', 'cyberpunk-ui.zip', 'application/zip', 52428800, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'documentation', 'products/cyberpunk-ui/documentation.pdf', 'documentation.pdf', 'application/pdf', 1048576, 1),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb101', 'license', 'products/cyberpunk-ui/license.txt', 'license.txt', 'text/plain', 2048, 2),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb102', 'deliverable', 'products/neon-mech/pack.zip', 'neon-mech-3d.zip', 'application/zip', 120586240, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb103', 'deliverable', 'products/react-dashboard/repo.zip', 'react-dashboard-starter.zip', 'application/zip', 8388608, 0),
    ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb104', 'deliverable', 'products/portrait-lora/models.zip', 'portrait-lora-pack.zip', 'application/zip', 214748364, 0);

-- MemoryBuy 10x10 canvas
INSERT INTO canvases (id, product_id, title, rows, cols, cell_price, currency, status)
VALUES (
    'dddddddd-dddd-dddd-dddd-ddddddddd101',
    'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbb105',
    'MemoryBuy Canvas #1',
    10, 10, 1.00, 'TON', 'active'
)
ON CONFLICT (product_id) DO NOTHING;

INSERT INTO canvas_cells (canvas_id, row_index, col_index)
SELECT
    'dddddddd-dddd-dddd-dddd-ddddddddd101'::uuid,
    r.row_index,
    c.col_index
FROM generate_series(0, 9) AS r(row_index)
CROSS JOIN generate_series(0, 9) AS c(col_index)
ON CONFLICT (canvas_id, row_index, col_index) DO NOTHING;
