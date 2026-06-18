import { useQuery } from '@tanstack/react-query';
import { useSearchParams } from 'react-router-dom';
import { categoriesApi, productsApi } from '../api';
import { PageTransition } from '../components/PageTransition';
import { ProductGrid } from '../components/ProductGrid';

export function CatalogPage() {
  const [params, setParams] = useSearchParams();
  const page = Number(params.get('page') || 1);
  const search = params.get('search') || '';
  const category_id = params.get('category_id') || undefined;
  const sort = params.get('sort') || 'name';
  const featured = params.get('featured') === 'true' ? true : undefined;
  const trending = params.get('trending') === 'true' ? true : undefined;

  const { data: categories } = useQuery({
    queryKey: ['categories'],
    queryFn: async () => (await categoriesApi.list()).data,
  });

  const { data, isLoading } = useQuery({
    queryKey: ['products', page, search, category_id, sort, featured, trending],
    queryFn: async () =>
      (
        await productsApi.list({
          page,
          per_page: 12,
          search: search || undefined,
          category_id,
          sort,
          featured,
          trending,
        })
      ).data,
  });

  return (
    <PageTransition>
      <div className="mx-auto max-w-7xl px-4 py-8">
        <h1 className="font-display mb-8 text-4xl font-bold">Catalog</h1>

        <div className="mb-8 flex flex-col gap-4 lg:flex-row">
          <input
            type="search"
            placeholder="Search products..."
            defaultValue={search}
            onChange={(e) => {
              const next = new URLSearchParams(params);
              if (e.target.value) next.set('search', e.target.value);
              else next.delete('search');
              next.set('page', '1');
              setParams(next);
            }}
            className="input-field max-w-md"
          />
          <select
            value={category_id || ''}
            onChange={(e) => {
              const next = new URLSearchParams(params);
              if (e.target.value) next.set('category_id', e.target.value);
              else next.delete('category_id');
              next.set('page', '1');
              setParams(next);
            }}
            className="input-field max-w-xs"
          >
            <option value="">All Categories</option>
            {categories?.map((c) => (
              <option key={c.id} value={c.id}>{c.name}</option>
            ))}
          </select>
          <select
            value={sort}
            onChange={(e) => {
              const next = new URLSearchParams(params);
              next.set('sort', e.target.value);
              setParams(next);
            }}
            className="input-field max-w-xs"
          >
            <option value="name">Name</option>
            <option value="price_asc">Price: Low to High</option>
            <option value="price_desc">Price: High to Low</option>
            <option value="rating">Rating</option>
            <option value="newest">Newest</option>
          </select>
        </div>

        <ProductGrid products={data?.items ?? []} loading={isLoading} />

        {data && data.total_pages > 1 && (
          <div className="mt-8 flex justify-center gap-2">
            {Array.from({ length: data.total_pages }, (_, i) => i + 1).map((p) => (
              <button
                key={p}
                onClick={() => {
                  const next = new URLSearchParams(params);
                  next.set('page', String(p));
                  setParams(next);
                }}
                className={`rounded-lg px-4 py-2 ${p === page ? 'bg-accent text-white' : 'glass'}`}
              >
                {p}
              </button>
            ))}
          </div>
        )}
      </div>
    </PageTransition>
  );
}
