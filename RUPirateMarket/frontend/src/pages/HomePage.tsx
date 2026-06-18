import { useQuery } from '@tanstack/react-query';
import { motion } from 'framer-motion';
import { ArrowRight, ChevronDown } from 'lucide-react';
import { Link } from 'react-router-dom';
import { categoriesApi, homeApi, productsApi } from '../api';
import { PageTransition } from '../components/PageTransition';
import { ProductGrid } from '../components/ProductGrid';

const faqs = [
  { q: 'Are products real?', a: 'No. All products are fictional demo items created for showcase purposes.' },
  { q: 'Can I make real purchases?', a: 'No. Checkout is simulated. No payment processing occurs.' },
  { q: 'Is my data stored?', a: 'Demo accounts and orders are stored locally in the demo database for testing.' },
];

const testimonials = [
  { name: 'Alex M.', text: 'Stunning UI and smooth experience. Perfect demo marketplace.', rating: 5 },
  { name: 'Sarah K.', text: 'The dark luxury theme feels incredibly premium.', rating: 5 },
  { name: 'James L.', text: 'Great showcase of modern e-commerce architecture.', rating: 5 },
];

export function HomePage() {
  const { data: stats } = useQuery({ queryKey: ['home-stats'], queryFn: async () => (await homeApi.stats()).data });
  const { data: featured } = useQuery({
    queryKey: ['featured'],
    queryFn: async () => (await productsApi.list({ featured: true, per_page: 4 })).data,
  });
  const { data: trending } = useQuery({
    queryKey: ['trending'],
    queryFn: async () => (await productsApi.list({ trending: true, per_page: 4 })).data,
  });
  const { data: newArrivals } = useQuery({
    queryKey: ['new-arrivals'],
    queryFn: async () => (await productsApi.list({ is_new: true, per_page: 4 })).data,
  });
  const { data: categories } = useQuery({
    queryKey: ['categories'],
    queryFn: async () => (await categoriesApi.list()).data,
  });

  return (
    <PageTransition>
      <section className="relative overflow-hidden px-4 py-24">
        <div className="absolute inset-0 bg-gradient-to-br from-accent/20 via-transparent to-transparent" />
        <div className="relative mx-auto max-w-7xl text-center">
          <motion.h1
            initial={{ opacity: 0, y: 30 }}
            animate={{ opacity: 1, y: 0 }}
            className="font-display text-5xl font-bold tracking-tight md:text-7xl"
          >
            Discover <span className="text-accent">Premium</span> Demo Products
          </motion.h1>
          <p className="mx-auto mt-6 max-w-2xl text-lg text-gray-400">
            Experience a luxury marketplace built for demonstration. Explore fictional products with a premium shopping UX.
          </p>
          <div className="mt-10 flex flex-wrap justify-center gap-4">
            <Link to="/catalog" className="btn-primary">
              Browse Catalog <ArrowRight className="h-4 w-4" />
            </Link>
            <Link to="/register" className="btn-ghost">Create Demo Account</Link>
          </div>
        </div>
      </section>

      {stats && (
        <section className="mx-auto max-w-7xl px-4 py-12">
          <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
            {[
              { label: 'Products', value: stats.products_count },
              { label: 'Categories', value: stats.categories_count },
              { label: 'Demo Orders', value: stats.orders_count },
              { label: 'Happy Users', value: stats.happy_customers },
            ].map((s) => (
              <div key={s.label} className="glass p-6 text-center">
                <div className="text-3xl font-bold text-accent">{s.value}</div>
                <div className="mt-1 text-sm text-gray-400">{s.label}</div>
              </div>
            ))}
          </div>
        </section>
      )}

      <section className="mx-auto max-w-7xl px-4 py-16">
        <h2 className="font-display mb-8 text-3xl font-bold">Featured Products</h2>
        <ProductGrid products={featured?.items ?? []} />
      </section>

      <section className="mx-auto max-w-7xl px-4 py-16">
        <h2 className="font-display mb-8 text-3xl font-bold">Popular Categories</h2>
        <div className="grid grid-cols-2 gap-4 md:grid-cols-3 lg:grid-cols-6">
          {categories?.map((cat) => (
            <Link
              key={cat.id}
              to={`/catalog?category_id=${cat.id}`}
              className="glass-hover group overflow-hidden"
            >
              {cat.image_url && (
                <img src={cat.image_url} alt={cat.name} className="aspect-square object-cover opacity-70 group-hover:opacity-100" />
              )}
              <div className="p-4 text-center font-semibold">{cat.name}</div>
            </Link>
          ))}
        </div>
      </section>

      <section className="mx-auto max-w-7xl px-4 py-16">
        <h2 className="font-display mb-8 text-3xl font-bold">New Arrivals</h2>
        <ProductGrid products={newArrivals?.items ?? []} />
      </section>

      <section className="mx-auto max-w-7xl px-4 py-16">
        <h2 className="font-display mb-8 text-3xl font-bold">Trending Now</h2>
        <ProductGrid products={trending?.items ?? []} />
      </section>

      <section className="mx-auto max-w-7xl px-4 py-16">
        <h2 className="font-display mb-8 text-3xl font-bold">Testimonials</h2>
        <div className="grid gap-6 md:grid-cols-3">
          {testimonials.map((t) => (
            <div key={t.name} className="glass p-6">
              <div className="mb-2 text-accent">{'★'.repeat(t.rating)}</div>
              <p className="text-gray-300">"{t.text}"</p>
              <p className="mt-4 text-sm font-semibold text-accent">{t.name}</p>
            </div>
          ))}
        </div>
      </section>

      <section className="mx-auto max-w-3xl px-4 py-16">
        <h2 className="font-display mb-8 text-center text-3xl font-bold">FAQ</h2>
        <div className="space-y-4">
          {faqs.map((faq) => (
            <details key={faq.q} className="glass group p-4">
              <summary className="flex cursor-pointer items-center justify-between font-semibold">
                {faq.q}
                <ChevronDown className="h-4 w-4 transition-transform group-open:rotate-180" />
              </summary>
              <p className="mt-3 text-gray-400">{faq.a}</p>
            </details>
          ))}
        </div>
      </section>
    </PageTransition>
  );
}
