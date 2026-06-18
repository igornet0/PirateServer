-- Demo seed data for TGMarket

INSERT INTO categories (id, name, slug, description, image_url) VALUES
    ('11111111-1111-1111-1111-111111111101', 'Electronics', 'electronics', 'Cutting-edge gadgets and devices', 'https://images.unsplash.com/photo-1498049794561-7780e7231661?w=400'),
    ('11111111-1111-1111-1111-111111111102', 'Fashion', 'fashion', 'Premium apparel and accessories', 'https://images.unsplash.com/photo-1445205170230-053b83016050?w=400'),
    ('11111111-1111-1111-1111-111111111103', 'Home & Living', 'home-living', 'Luxury home essentials', 'https://images.unsplash.com/photo-1616486338812-3dadae4b4ace?w=400'),
    ('11111111-1111-1111-1111-111111111104', 'Sports', 'sports', 'Performance gear and equipment', 'https://images.unsplash.com/photo-1461896836934-ffe607ba7951?w=400'),
    ('11111111-1111-1111-1111-111111111105', 'Beauty', 'beauty', 'Premium skincare and cosmetics', 'https://images.unsplash.com/photo-1596462502278-27bfdc403348?w=400'),
    ('11111111-1111-1111-1111-111111111106', 'Gaming', 'gaming', 'Next-gen gaming products', 'https://images.unsplash.com/photo-1542751371-adc38448a05e?w=400');

-- Admin user: admin@tgmarket.demo / DemoAdmin123!
-- Password hash generated with Argon2
INSERT INTO users (id, email, password_hash, name, role_id) VALUES
    ('22222222-2222-2222-2222-222222222201', 'admin@tgmarket.demo', '$argon2id$v=19$m=19456,t=2,p=1$demo_salt_placeholder$demo_hash_placeholder', 'Demo Admin', 2),
    ('22222222-2222-2222-2222-222222222202', 'user@tgmarket.demo', '$argon2id$v=19$m=19456,t=2,p=1$demo_salt_placeholder$demo_hash_placeholder', 'Demo User', 1);

INSERT INTO products (id, name, slug, description, price, category_id, stock, rating, review_count, featured, trending, is_new) VALUES
    ('33333333-3333-3333-3333-333333333301', 'Quantum Pro Headphones', 'quantum-pro-headphones', 'Premium wireless headphones with active noise cancellation and 40-hour battery life. Demo product only.', 349.99, '11111111-1111-1111-1111-111111111101', 50, 4.8, 128, TRUE, TRUE, FALSE),
    ('33333333-3333-3333-3333-333333333302', 'Neon Edge Smartwatch', 'neon-edge-smartwatch', 'Sleek smartwatch with health tracking, GPS, and premium titanium build. Fictional demo item.', 599.99, '11111111-1111-1111-1111-111111111101', 30, 4.6, 89, TRUE, FALSE, TRUE),
    ('33333333-3333-3333-3333-333333333303', 'Velvet Noir Jacket', 'velvet-noir-jacket', 'Handcrafted luxury jacket with Italian velvet and silk lining. Demo fashion item.', 899.00, '11111111-1111-1111-1111-111111111102', 15, 4.9, 45, TRUE, TRUE, FALSE),
    ('33333333-3333-3333-3333-333333333304', 'Carbon Fiber Sneakers', 'carbon-fiber-sneakers', 'Ultra-light performance sneakers with carbon fiber sole. Not a real product.', 449.50, '11111111-1111-1111-1111-111111111102', 40, 4.7, 67, FALSE, TRUE, TRUE),
    ('33333333-3333-3333-3333-333333333305', 'Obsidian Desk Lamp', 'obsidian-desk-lamp', 'Minimalist desk lamp with adjustable color temperature and wireless charging base.', 189.99, '11111111-1111-1111-1111-111111111103', 60, 4.5, 34, FALSE, FALSE, TRUE),
    ('33333333-3333-3333-3333-333333333306', 'Crystal Vase Set', 'crystal-vase-set', 'Hand-blown crystal vase collection. Three-piece demo set.', 279.00, '11111111-1111-1111-1111-111111111103', 25, 4.8, 22, TRUE, FALSE, FALSE),
    ('33333333-3333-3333-3333-333333333307', 'Pro Runner Elite', 'pro-runner-elite', 'Professional running shoes with adaptive cushioning technology. Demo sports gear.', 219.99, '11111111-1111-1111-1111-111111111104', 80, 4.6, 156, FALSE, TRUE, FALSE),
    ('33333333-3333-3333-3333-333333333308', 'Titan Yoga Mat', 'titan-yoga-mat', 'Premium eco-friendly yoga mat with alignment guides. Fictional demo product.', 129.00, '11111111-1111-1111-1111-111111111104', 100, 4.4, 78, FALSE, FALSE, TRUE),
    ('33333333-3333-3333-3333-333333333309', 'Rose Gold Serum', 'rose-gold-serum', 'Luxury anti-aging serum with 24K gold particles. Demo beauty product.', 159.99, '11111111-1111-1111-1111-111111111105', 45, 4.9, 203, TRUE, TRUE, FALSE),
    ('33333333-3333-3333-3333-333333333310', 'Midnight Lip Collection', 'midnight-lip-collection', 'Limited edition lip color set in premium packaging. Demo only.', 89.99, '11111111-1111-1111-1111-111111111105', 70, 4.7, 91, FALSE, FALSE, TRUE),
    ('33333333-3333-3333-3333-333333333311', 'Shadow Strike Controller', 'shadow-strike-controller', 'Pro gaming controller with haptic feedback and customizable RGB. Demo gaming gear.', 179.99, '11111111-1111-1111-1111-111111111106', 55, 4.8, 112, TRUE, TRUE, TRUE),
    ('33333333-3333-3333-3333-333333333312', 'Neural VR Headset', 'neural-vr-headset', 'Next-generation VR headset with 8K per-eye resolution. Fictional demo device.', 1299.00, '11111111-1111-1111-1111-111111111106', 10, 4.9, 48, TRUE, TRUE, TRUE);

INSERT INTO product_images (product_id, url, is_primary, sort_order) VALUES
    ('33333333-3333-3333-3333-333333333301', 'https://images.unsplash.com/photo-1505740420928-5e560c06d30e?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333302', 'https://images.unsplash.com/photo-1523275335684-37898b6baf30?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333303', 'https://images.unsplash.com/photo-1551028711-00167b16eac5?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333304', 'https://images.unsplash.com/photo-1542291026-7eec264c27ff?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333305', 'https://images.unsplash.com/photo-1507473885765-e6ed057f782c?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333306', 'https://images.unsplash.com/photo-1578500136312-860948562cb3?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333307', 'https://images.unsplash.com/photo-1542291026-7eec264c27ff?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333308', 'https://images.unsplash.com/photo-1601925260368-ae2f83cf8b44?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333309', 'https://images.unsplash.com/photo-1620916564550-0a8d0c0a8f0c?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333310', 'https://images.unsplash.com/photo-1586495777744-4413f21062fa?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333311', 'https://images.unsplash.com/photo-1612287230202-1ff1d85c1f53?w=800', TRUE, 0),
    ('33333333-3333-3333-3333-333333333312', 'https://images.unsplash.com/photo-1622979135225-d2bb616c0646?w=800', TRUE, 0);

INSERT INTO reviews (user_id, product_id, rating, comment) VALUES
    ('22222222-2222-2222-2222-222222222202', '33333333-3333-3333-3333-333333333301', 5, 'Amazing demo headphones! Sound quality is incredible for a fictional product.'),
    ('22222222-2222-2222-2222-222222222202', '33333333-3333-3333-3333-333333333303', 5, 'The velvet is so luxurious. Great demo marketplace experience.'),
    ('22222222-2222-2222-2222-222222222202', '33333333-3333-3333-3333-333333333311', 4, 'Responsive controls and great feel. Perfect for showcasing the platform.');
