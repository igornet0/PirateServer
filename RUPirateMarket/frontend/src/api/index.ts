import api from './client';
import type {
  AuthResponse,
  CartItem,
  Category,
  DashboardStats,
  HomeStats,
  Notification,
  Order,
  OrderDetail,
  PaginatedResponse,
  Product,
  ProductDetail,
  Review,
  User,
  WishlistItem,
} from '../types';

export const authApi = {
  register: (data: { email: string; password: string; name: string }) =>
    api.post<AuthResponse>('/auth/register', data),
  login: (data: { email: string; password: string }) =>
    api.post<AuthResponse>('/auth/login', data),
  logout: () => api.post('/auth/logout'),
};

export const productsApi = {
  list: (params?: Record<string, unknown>) =>
    api.get<PaginatedResponse<Product>>('/products', { params }),
  get: (id: string) => api.get<ProductDetail>(`/products/${id}`),
  related: (id: string) => api.get<Product[]>(`/products/${id}/related`),
  recentlyViewed: () => api.get<Product[]>('/products/recently-viewed'),
  create: (data: Record<string, unknown>) => api.post<ProductDetail>('/products', data),
  update: (id: string, data: Record<string, unknown>) =>
    api.put<ProductDetail>(`/products/${id}`, data),
  delete: (id: string) => api.delete(`/products/${id}`),
};

export const categoriesApi = {
  list: () => api.get<Category[]>('/categories'),
  get: (id: string) => api.get<Category>(`/categories/${id}`),
  create: (data: Record<string, unknown>) => api.post<Category>('/categories', data),
  update: (id: string, data: Record<string, unknown>) =>
    api.put<Category>(`/categories/${id}`, data),
  delete: (id: string) => api.delete(`/categories/${id}`),
};

export const cartApi = {
  list: () => api.get<CartItem[]>('/cart'),
  add: (product_id: string, quantity: number) =>
    api.post('/cart/items', { product_id, quantity }),
  update: (id: string, quantity: number) =>
    api.put(`/cart/items/${id}`, { quantity }),
  remove: (id: string) => api.delete(`/cart/items/${id}`),
};

export const ordersApi = {
  list: () => api.get<Order[]>('/orders'),
  get: (id: string) => api.get<OrderDetail>(`/orders/${id}`),
  checkout: (data: Record<string, unknown>) =>
    api.post<OrderDetail>('/orders/checkout', data),
  updateStatus: (id: string, status: string) =>
    api.put(`/orders/${id}/status`, { status }),
  delete: (id: string) => api.delete(`/orders/${id}`),
};

export const usersApi = {
  me: () => api.get<User>('/users/me'),
  list: () => api.get<User[]>('/users'),
  update: (id: string, data: Record<string, unknown>) =>
    api.put<User>(`/users/${id}`, data),
  delete: (id: string) => api.delete(`/users/${id}`),
};

export const reviewsApi = {
  list: (productId: string) =>
    api.get<Review[]>(`/products/${productId}/reviews`),
  create: (productId: string, data: { rating: number; comment?: string }) =>
    api.post(`/products/${productId}/reviews`, data),
};

export const wishlistApi = {
  list: () => api.get<WishlistItem[]>('/wishlist'),
  add: (productId: string) => api.post(`/wishlist/${productId}`),
  remove: (productId: string) => api.delete(`/wishlist/${productId}`),
};

export const notificationsApi = {
  list: () => api.get<Notification[]>('/notifications'),
  markRead: (id: string) => api.post(`/notifications/${id}/read`),
  markAllRead: () => api.post('/notifications/read-all'),
};

export const adminApi = {
  dashboard: () => api.get<DashboardStats>('/admin/dashboard'),
};

export const homeApi = {
  stats: () => api.get<HomeStats>('/home/stats'),
};
