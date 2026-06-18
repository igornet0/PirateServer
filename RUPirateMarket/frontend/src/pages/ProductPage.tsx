import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { motion } from 'framer-motion';
import { Heart, Minus, Plus, ShoppingCart, Star } from 'lucide-react';
import { useState } from 'react';
import { Link, useParams } from 'react-router-dom';
import { cartApi, productsApi, reviewsApi, wishlistApi } from '../api';
import { PageTransition } from '../components/PageTransition';
import { ProductGrid } from '../components/ProductGrid';
import { useAuthStore } from '../store/authStore';
import { useCartStore } from '../store/cartStore';

export function ProductPage() {
  const { id } = useParams<{ id: string }>();
  const [qty, setQty] = useState(1);
  const [rating, setRating] = useState(5);
  const [comment, setComment] = useState('');
  const token = useAuthStore((s) => s.token);
  const qc = useQueryClient();

  const { data: product, isLoading } = useQuery({
    queryKey: ['product', id],
    queryFn: async () => (await productsApi.get(id!)).data,
    enabled: !!id,
  });

  const { data: related } = useQuery({
    queryKey: ['related', id],
    queryFn: async () => (await productsApi.related(id!)).data,
    enabled: !!id,
  });

  const { data: reviews } = useQuery({
    queryKey: ['reviews', id],
    queryFn: async () => (await reviewsApi.list(id!)).data,
    enabled: !!id,
  });

  const addToCart = useMutation({
    mutationFn: () => cartApi.add(id!, qty),
    onSuccess: async () => {
      const { data } = await cartApi.list();
      useCartStore.getState().setItemCount(data.reduce((s, i) => s + i.quantity, 0));
      qc.invalidateQueries({ queryKey: ['cart'] });
    },
  });

  const addWishlist = useMutation({
    mutationFn: () => wishlistApi.add(id!),
  });

  const submitReview = useMutation({
    mutationFn: () => reviewsApi.create(id!, { rating, comment }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['reviews', id] }),
  });

  if (isLoading || !product) {
    return <div className="mx-auto max-w-7xl px-4 py-8"><div className="skeleton h-96 w-full" /></div>;
  }

  const image = product.images[0]?.url;

  return (
    <PageTransition>
      <div className="mx-auto max-w-7xl px-4 py-8">
        <div className="grid gap-12 lg:grid-cols-2">
          <motion.div initial={{ opacity: 0, x: -20 }} animate={{ opacity: 1, x: 0 }} className="glass overflow-hidden">
            {image ? (
              <img src={image} alt={product.name} className="aspect-square w-full object-cover" />
            ) : (
              <div className="skeleton aspect-square" />
            )}
          </motion.div>

          <div>
            <span className="text-sm text-accent">{product.category_name}</span>
            <h1 className="font-display mt-2 text-4xl font-bold">{product.name}</h1>
            <div className="mt-4 flex items-center gap-2">
              <Star className="h-5 w-5 fill-accent text-accent" />
              <span className="text-lg">{product.rating}</span>
              <span className="text-gray-400">({product.review_count} reviews)</span>
            </div>
            <p className="mt-6 text-3xl font-bold text-accent">${product.price}</p>
            <p className="mt-6 leading-relaxed text-gray-300">{product.description}</p>
            <p className="mt-2 text-sm text-gray-500">Stock: {product.stock} (demo)</p>

            <div className="mt-8 flex items-center gap-4">
              <div className="flex items-center rounded-xl border border-white/10">
                <button onClick={() => setQty(Math.max(1, qty - 1))} className="p-3"><Minus className="h-4 w-4" /></button>
                <span className="px-4 font-semibold">{qty}</span>
                <button onClick={() => setQty(qty + 1)} className="p-3"><Plus className="h-4 w-4" /></button>
              </div>
              {token ? (
                <>
                  <button onClick={() => addToCart.mutate()} className="btn-primary flex-1">
                    <ShoppingCart className="h-4 w-4" /> Add to Cart
                  </button>
                  <button onClick={() => addWishlist.mutate()} className="btn-ghost">
                    <Heart className="h-4 w-4" />
                  </button>
                </>
              ) : (
                <Link to="/login" className="btn-primary">Sign in to purchase (demo)</Link>
              )}
            </div>
          </div>
        </div>

        <section className="mt-16">
          <h2 className="font-display mb-6 text-2xl font-bold">Reviews</h2>
          <div className="space-y-4">
            {reviews?.map((r) => (
              <div key={r.id} className="glass p-4">
                <div className="flex items-center gap-2">
                  <span className="font-semibold">{r.user_name}</span>
                  <span className="text-accent">{'★'.repeat(r.rating)}</span>
                </div>
                {r.comment && <p className="mt-2 text-gray-400">{r.comment}</p>}
              </div>
            ))}
          </div>
          {token && (
            <form
              onSubmit={(e) => { e.preventDefault(); submitReview.mutate(); }}
              className="glass mt-6 space-y-4 p-6"
            >
              <h3 className="font-semibold">Write a Review</h3>
              <select value={rating} onChange={(e) => setRating(Number(e.target.value))} className="input-field max-w-xs">
                {[5, 4, 3, 2, 1].map((n) => <option key={n} value={n}>{n} stars</option>)}
              </select>
              <textarea value={comment} onChange={(e) => setComment(e.target.value)} className="input-field" rows={3} placeholder="Your review..." />
              <button type="submit" className="btn-primary">Submit Review</button>
            </form>
          )}
        </section>

        {related && related.length > 0 && (
          <section className="mt-16">
            <h2 className="font-display mb-6 text-2xl font-bold">Related Products</h2>
            <ProductGrid products={related} />
          </section>
        )}
      </div>
    </PageTransition>
  );
}
