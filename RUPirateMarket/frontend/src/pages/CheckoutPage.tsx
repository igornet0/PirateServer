import { zodResolver } from '@hookform/resolvers/zod';
import { useMutation } from '@tanstack/react-query';
import { AlertTriangle } from 'lucide-react';
import { useForm } from 'react-hook-form';
import { useNavigate } from 'react-router-dom';
import { z } from 'zod';
import { ordersApi } from '../api';
import { DisclaimerBanner } from '../components/DisclaimerBanner';
import { PageTransition } from '../components/PageTransition';
import { DEMO_CHECKOUT_WARNING } from '../lib/constants';
import { useAuthStore } from '../store/authStore';

const schema = z.object({
  name: z.string().min(2),
  email: z.string().email(),
  address: z.string().min(10),
  phone: z.string().optional(),
  payment_method: z.enum(['demo_visa', 'demo_mastercard', 'demo_crypto']),
});

type FormData = z.infer<typeof schema>;

export function CheckoutPage() {
  const navigate = useNavigate();
  const user = useAuthStore((s) => s.user);
  const { register, handleSubmit, formState: { errors } } = useForm<FormData>({
    resolver: zodResolver(schema),
    defaultValues: {
      name: user?.name || '',
      email: user?.email || '',
      payment_method: 'demo_visa',
    },
  });

  const checkout = useMutation({
    mutationFn: (data: FormData) => ordersApi.checkout(data),
    onSuccess: (res) => navigate(`/profile?order=${res.data.id}`),
  });

  return (
    <PageTransition>
      <div className="mx-auto max-w-2xl px-4 py-8">
        <h1 className="font-display mb-6 text-4xl font-bold">Checkout</h1>

        <div className="mb-6">
          <DisclaimerBanner />
        </div>

        <div className="mb-8 flex items-center gap-3 rounded-xl border border-yellow-500/30 bg-yellow-500/10 p-4 text-yellow-400">
          <AlertTriangle className="h-5 w-5 shrink-0" />
          <p className="font-medium">{DEMO_CHECKOUT_WARNING}</p>
        </div>

        <form onSubmit={handleSubmit((d) => checkout.mutate(d))} className="glass space-y-6 p-6">
          <div>
            <label className="mb-2 block text-sm text-gray-400">Name</label>
            <input {...register('name')} className="input-field" />
            {errors.name && <p className="mt-1 text-sm text-red-400">{errors.name.message}</p>}
          </div>
          <div>
            <label className="mb-2 block text-sm text-gray-400">Email</label>
            <input {...register('email')} type="email" className="input-field" />
            {errors.email && <p className="mt-1 text-sm text-red-400">{errors.email.message}</p>}
          </div>
          <div>
            <label className="mb-2 block text-sm text-gray-400">Address</label>
            <textarea {...register('address')} className="input-field" rows={3} />
            {errors.address && <p className="mt-1 text-sm text-red-400">{errors.address.message}</p>}
          </div>
          <div>
            <label className="mb-2 block text-sm text-gray-400">Phone</label>
            <input {...register('phone')} className="input-field" />
          </div>
          <div>
            <label className="mb-2 block text-sm text-gray-400">Demo Payment Method</label>
            <select {...register('payment_method')} className="input-field">
              <option value="demo_visa">Demo Visa</option>
              <option value="demo_mastercard">Demo MasterCard</option>
              <option value="demo_crypto">Demo Crypto</option>
            </select>
          </div>
          <button type="submit" disabled={checkout.isPending} className="btn-primary w-full">
            {checkout.isPending ? 'Processing Demo Order...' : 'Place Demo Order'}
          </button>
        </form>
      </div>
    </PageTransition>
  );
}
