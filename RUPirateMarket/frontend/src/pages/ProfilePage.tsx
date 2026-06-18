import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useSearchParams } from 'react-router-dom';
import { notificationsApi, ordersApi, productsApi, usersApi } from '../api';
import { PageTransition } from '../components/PageTransition';
import { ProductGrid } from '../components/ProductGrid';

export function ProfilePage() {
  const [params] = useSearchParams();
  const orderId = params.get('order');
  const qc = useQueryClient();

  const { data: user } = useQuery({
    queryKey: ['me'],
    queryFn: async () => (await usersApi.me()).data,
  });

  const { data: orders } = useQuery({
    queryKey: ['orders'],
    queryFn: async () => (await ordersApi.list()).data,
  });

  const { data: notifications } = useQuery({
    queryKey: ['notifications'],
    queryFn: async () => (await notificationsApi.list()).data,
  });

  const { data: recentlyViewed } = useQuery({
    queryKey: ['recently-viewed'],
    queryFn: async () => (await productsApi.recentlyViewed()).data,
  });

  const markAllRead = useMutation({
    mutationFn: () => notificationsApi.markAllRead(),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['notifications'] }),
  });

  return (
    <PageTransition>
      <div className="mx-auto max-w-4xl px-4 py-8">
        <h1 className="font-display mb-8 text-4xl font-bold">Profile</h1>

        {user && (
          <div className="glass mb-8 p-6">
            <h2 className="text-xl font-semibold">{user.name}</h2>
            <p className="text-gray-400">{user.email}</p>
            <span className="mt-2 inline-block rounded-full bg-accent/20 px-3 py-1 text-xs text-accent">
              {user.role}
            </span>
          </div>
        )}

        {orderId && (
          <div className="glass mb-8 border border-accent/30 p-4 text-accent">
            Demo order placed successfully! Order ID: {orderId}
          </div>
        )}

        <section className="mb-12">
          <div className="mb-4 flex items-center justify-between">
            <h2 className="text-2xl font-bold">Notifications</h2>
            <button onClick={() => markAllRead.mutate()} className="text-sm text-accent hover:underline">
              Mark all read
            </button>
          </div>
          <div className="space-y-3">
            {notifications?.map((n) => (
              <div key={n.id} className={`glass p-4 ${!n.is_read ? 'border-accent/30' : ''}`}>
                <h3 className="font-semibold">{n.title}</h3>
                <p className="text-sm text-gray-400">{n.message}</p>
              </div>
            ))}
          </div>
        </section>

        <section className="mb-12">
          <h2 className="mb-4 text-2xl font-bold">Order History</h2>
          <div className="space-y-4">
            {orders?.map((order) => (
              <div key={order.id} className="glass p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <span className="rounded-full bg-accent/20 px-2 py-1 text-xs text-accent">Demo Order</span>
                    <p className="mt-2 font-mono text-sm text-gray-400">{order.id.slice(0, 8)}...</p>
                  </div>
                  <div className="text-right">
                    <p className="font-bold text-accent">${order.total}</p>
                    <p className="text-sm text-gray-400">{new Date(order.created_at).toLocaleDateString()}</p>
                  </div>
                </div>
              </div>
            ))}
            {!orders?.length && <p className="text-gray-400">No demo orders yet</p>}
          </div>
        </section>

        {recentlyViewed && recentlyViewed.length > 0 && (
          <section>
            <h2 className="mb-6 text-2xl font-bold">Recently Viewed</h2>
            <ProductGrid products={recentlyViewed} />
          </section>
        )}
      </div>
    </PageTransition>
  );
}
