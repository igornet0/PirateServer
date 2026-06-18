import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Minus, Plus, Trash2 } from 'lucide-react';
import { Link } from 'react-router-dom';
import { cartApi } from '../api';
import { PageTransition } from '../components/PageTransition';
import { useCartStore } from '../store/cartStore';

export function CartPage() {
  const qc = useQueryClient();
  const { data: items, isLoading } = useQuery({
    queryKey: ['cart'],
    queryFn: async () => (await cartApi.list()).data,
  });

  const updateQty = useMutation({
    mutationFn: ({ id, quantity }: { id: string; quantity: number }) => cartApi.update(id, quantity),
    onSuccess: async () => {
      qc.invalidateQueries({ queryKey: ['cart'] });
      const { data } = await cartApi.list();
      useCartStore.getState().setItemCount(data.reduce((s, i) => s + i.quantity, 0));
    },
  });

  const remove = useMutation({
    mutationFn: (id: string) => cartApi.remove(id),
    onSuccess: async () => {
      qc.invalidateQueries({ queryKey: ['cart'] });
      const { data } = await cartApi.list();
      useCartStore.getState().setItemCount(data.reduce((s, i) => s + i.quantity, 0));
    },
  });

  const subtotal = items?.reduce((s, i) => s + Number(i.price) * i.quantity, 0) ?? 0;

  return (
    <PageTransition>
      <div className="mx-auto max-w-4xl px-4 py-8">
        <h1 className="font-display mb-8 text-4xl font-bold">Shopping Cart</h1>

        {isLoading ? (
          <div className="skeleton h-48" />
        ) : !items?.length ? (
          <div className="glass p-12 text-center">
            <p className="text-gray-400">Your cart is empty</p>
            <Link to="/catalog" className="btn-primary mt-6 inline-flex">Browse Catalog</Link>
          </div>
        ) : (
          <div className="space-y-6">
            {items.map((item) => (
              <div key={item.id} className="glass flex flex-col gap-4 p-4 sm:flex-row sm:items-center">
                {item.image_url && (
                  <img src={item.image_url} alt={item.name} className="h-24 w-24 rounded-xl object-cover" />
                )}
                <div className="flex-1">
                  <h3 className="font-semibold">{item.name}</h3>
                  <p className="text-accent">${item.price}</p>
                </div>
                <div className="flex items-center gap-3">
                  <button onClick={() => updateQty.mutate({ id: item.id, quantity: item.quantity - 1 })} className="rounded-lg border border-white/10 p-2">
                    <Minus className="h-4 w-4" />
                  </button>
                  <span className="w-8 text-center">{item.quantity}</span>
                  <button onClick={() => updateQty.mutate({ id: item.id, quantity: item.quantity + 1 })} className="rounded-lg border border-white/10 p-2">
                    <Plus className="h-4 w-4" />
                  </button>
                  <button onClick={() => remove.mutate(item.id)} className="rounded-lg p-2 text-red-400 hover:bg-red-400/10">
                    <Trash2 className="h-4 w-4" />
                  </button>
                </div>
                <div className="font-semibold">${(Number(item.price) * item.quantity).toFixed(2)}</div>
              </div>
            ))}

            <div className="glass p-6">
              <div className="flex justify-between text-lg">
                <span>Subtotal (demo)</span>
                <span className="font-bold text-accent">${subtotal.toFixed(2)}</span>
              </div>
              <Link to="/checkout" className="btn-primary mt-6 block w-full text-center">
                Proceed to Demo Checkout
              </Link>
            </div>
          </div>
        )}
      </div>
    </PageTransition>
  );
}
