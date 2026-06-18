import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ordersApi } from '../../api';

export function AdminOrders() {
  const qc = useQueryClient();
  const { data: orders } = useQuery({
    queryKey: ['admin-orders'],
    queryFn: async () => (await ordersApi.list()).data,
  });

  const updateStatus = useMutation({
    mutationFn: ({ id, status }: { id: string; status: string }) => ordersApi.updateStatus(id, status),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin-orders'] }),
  });

  return (
    <div>
      <h2 className="mb-6 text-2xl font-bold">Order Management</h2>
      <div className="space-y-4">
        {orders?.map((order) => (
          <div key={order.id} className="glass p-4">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div>
                <span className="rounded-full bg-accent/20 px-2 py-1 text-xs text-accent">Demo Order</span>
                <p className="mt-2 font-semibold">{order.customer_name}</p>
                <p className="text-sm text-gray-400">{order.customer_email}</p>
                <p className="text-sm text-gray-400">{order.shipping_address}</p>
                <p className="mt-1 text-xs text-gray-500">Payment: {order.payment_method}</p>
              </div>
              <div className="text-right">
                <p className="text-xl font-bold text-accent">${order.total}</p>
                <select
                  value={order.status}
                  onChange={(e) => updateStatus.mutate({ id: order.id, status: e.target.value })}
                  className="input-field mt-2 text-sm"
                >
                  <option value="demo_pending">Demo Pending</option>
                  <option value="demo_completed">Demo Completed</option>
                  <option value="demo_shipped">Demo Shipped</option>
                  <option value="demo_cancelled">Demo Cancelled</option>
                </select>
              </div>
            </div>
          </div>
        ))}
        {!orders?.length && <p className="text-gray-400">No demo orders yet</p>}
      </div>
    </div>
  );
}
