import { useQuery } from '@tanstack/react-query';
import { Link } from 'react-router-dom';
import { wishlistApi } from '../api';
import { PageTransition } from '../components/PageTransition';

export function WishlistPage() {
  const { data: items, isLoading } = useQuery({
    queryKey: ['wishlist'],
    queryFn: async () => (await wishlistApi.list()).data,
  });

  return (
    <PageTransition>
      <div className="mx-auto max-w-4xl px-4 py-8">
        <h1 className="font-display mb-8 text-4xl font-bold">Wishlist</h1>
        {isLoading ? (
          <div className="skeleton h-48" />
        ) : !items?.length ? (
          <div className="glass p-12 text-center text-gray-400">
            <p>Your wishlist is empty</p>
            <Link to="/catalog" className="btn-primary mt-6 inline-flex">Browse Catalog</Link>
          </div>
        ) : (
          <div className="grid gap-4 sm:grid-cols-2">
            {items.map((item) => (
              <Link key={item.product_id} to={`/product/${item.product_id}`} className="glass-hover flex gap-4 p-4">
                {item.image_url && (
                  <img src={item.image_url} alt={item.name} className="h-20 w-20 rounded-xl object-cover" />
                )}
                <div>
                  <h3 className="font-semibold">{item.name}</h3>
                  <p className="text-accent">${item.price}</p>
                </div>
              </Link>
            ))}
          </div>
        )}
      </div>
    </PageTransition>
  );
}
