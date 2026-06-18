import { useQuery } from '@tanstack/react-query';
import { DollarSign, Package, ShoppingBag, Users } from 'lucide-react';
import { adminApi } from '../../api';

export function AdminDashboard() {
  const { data: stats, isLoading } = useQuery({
    queryKey: ['admin-dashboard'],
    queryFn: async () => (await adminApi.dashboard()).data,
  });

  if (isLoading) return <div className="skeleton h-64" />;

  const cards = [
    { label: 'Products', value: stats?.products_count, icon: Package },
    { label: 'Orders', value: stats?.orders_count, icon: ShoppingBag },
    { label: 'Users', value: stats?.users_count, icon: Users },
    { label: 'Demo Revenue', value: `$${stats?.revenue_total}`, icon: DollarSign },
  ];

  return (
    <div>
      <h2 className="mb-6 text-2xl font-bold">Dashboard</h2>
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {cards.map(({ label, value, icon: Icon }) => (
          <div key={label} className="glass p-6">
            <Icon className="mb-3 h-8 w-8 text-accent" />
            <div className="text-3xl font-bold">{value}</div>
            <div className="text-sm text-gray-400">{label}</div>
          </div>
        ))}
      </div>
      <p className="mt-6 text-sm text-gray-500">{stats?.demo_notice}</p>
    </div>
  );
}
