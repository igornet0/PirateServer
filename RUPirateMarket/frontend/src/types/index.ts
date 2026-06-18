export interface User {
  id: string;
  email: string;
  name: string;
  role: string;
  is_active: boolean;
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
}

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
  images: ProductImage[];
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
