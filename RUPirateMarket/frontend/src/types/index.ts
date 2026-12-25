export interface User {
  id: string;
  email: string;
  name: string;
  role: string;
  is_active: boolean;
  is_creator?: boolean;
  bio?: string;
  avatar_url?: string;
  wallet_address?: string;
  created_at: string;
}

export interface AuthResponse {
  token: string;
  user: User;
  demo_notice: string;
}

export interface Category {
  id: string;
  name: string;
  slug: string;
  description?: string;
  image_url?: string;
  kind?: string;
}

export type ProductType = 'digital_asset' | 'canvas' | 'collection' | 'bundle';
export type EditionType = 'unlimited' | 'limited' | 'one_of_one';
export type LicenseCode = 'personal' | 'commercial' | 'extended' | 'exclusive';
export type OwnershipStatus = 'active' | 'listed' | 'transferred' | 'revoked';

export interface Product {
  id: string;
  name: string;
  slug: string;
  description: string;
  price: string;
  category_id: string;
  stock: number;
  rating: string;
  review_count: number;
  featured: boolean;
  trending: boolean;
  is_new: boolean;
  creator_id?: string;
  product_type?: ProductType | string;
  status?: string;
  version?: string;
  total_size_bytes?: number;
  sales_count?: number;
  download_count?: number;
  view_count?: number;
  like_count?: number;
  secondary_royalty_bps?: number;
  transferable?: boolean;
  created_at: string;
}

export interface ProductImage {
  id: string;
  product_id: string;
  url: string;
  is_primary: boolean;
}

export interface ProductDetail {
  id: string;
  name: string;
  slug: string;
  description: string;
  price: string;
  category_id: string;
  category_name: string;
  stock: number;
  rating: string;
  review_count: number;
  featured: boolean;
  trending: boolean;
  is_new: boolean;
  creator_id?: string;
  product_type?: ProductType | string;
  status?: string;
  version?: string;
  total_size_bytes?: number;
  sales_count?: number;
  download_count?: number;
  view_count?: number;
  like_count?: number;
  secondary_royalty_bps?: number;
  transferable?: boolean;
  images: ProductImage[];
}

export interface LicenseTier {
  id: string;
  code: LicenseCode | string;
  name: string;
  description?: string;
  price: string;
  currency: string;
  transferable: boolean;
}

export interface Edition {
  id: string;
  name: string;
  edition_type: EditionType | string;
  max_supply?: number;
  sold_count: number;
  remaining?: number;
  primary_price: string;
  currency: string;
  is_active: boolean;
  licenses: LicenseTier[];
}

export interface Ownership {
  id: string;
  product_id: string;
  product_name: string;
  edition_id: string;
  license_tier_id: string;
  license_code: string;
  serial_number?: number;
  max_supply?: number;
  status: OwnershipStatus | string;
  transferable: boolean;
  acquired_via: string;
  acquired_at: string;
  listed_price?: string;
  currency?: string;
}

export interface ResaleListing {
  id: string;
  ownership_id: string;
  seller_id: string;
  price: string;
  currency: string;
  status: string;
  created_at: string;
}

export interface Canvas {
  id: string;
  product_id: string;
  title: string;
  rows: number;
  cols: number;
  cell_price: string;
  currency: string;
  status: string;
}

export interface CanvasCell {
  id: string;
  canvas_id: string;
  row_index: number;
  col_index: number;
  ownership_id?: string;
  image_url?: string;
}

export interface CreatorDashboardStats {
  sales_total: string;
  products_count: number;
  orders_count: number;
  downloads_count: number;
  balance: string;
  currency: string;
}

export interface SaleSplitPreview {
  price: string;
  marketplace_fee: string;
  creator_royalty: string;
  seller_proceeds: string;
  marketplace_fee_bps: number;
  creator_royalty_bps: number;
}

export interface PaginatedResponse<T> {
  items: T[];
  total: number;
  page: number;
  per_page: number;
  total_pages: number;
}

export interface CartItem {
  id: string;
  product_id: string;
  name: string;
  price: string;
  quantity: number;
  image_url?: string;
  stock: number;
}

export interface Order {
  id: string;
  user_id: string;
  status: string;
  total: string;
  is_demo_order: boolean;
  customer_name: string;
  customer_email: string;
  customer_phone?: string;
  shipping_address: string;
  payment_method: string;
  created_at: string;
}

export interface OrderDetail extends Order {
  items: {
    id: string;
    product_id: string;
    product_name: string;
    quantity: number;
    price: string;
  }[];
  demo_label: string;
}

export interface Review {
  id: string;
  user_name: string;
  rating: number;
  comment?: string;
  created_at: string;
}

export interface DashboardStats {
  products_count: number;
  orders_count: number;
  users_count: number;
  revenue_total: string;
  demo_notice: string;
}

export interface HomeStats {
  products_count: number;
  categories_count: number;
  orders_count: number;
  happy_customers: number;
}

export interface Notification {
  id: string;
  title: string;
  message: string;
  is_read: boolean;
  created_at: string;
}

export interface WishlistItem {
  product_id: string;
  name: string;
  price: string;
  image_url?: string;
  rating: string;
}
