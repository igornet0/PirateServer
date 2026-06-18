import type { Product } from '../types';
import { ProductCard } from './ProductCard';
import { ProductSkeleton } from './Skeleton';

interface Props {
  products: Product[];
  loading?: boolean;
  imageMap?: Record<string, string>;
  onAddToCart?: (id: string) => void;
  onWishlist?: (id: string) => void;
}

export function ProductGrid({ products, loading, imageMap, onAddToCart, onWishlist }: Props) {
  if (loading) {
    return (
      <div className="grid grid-cols-1 gap-6 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
        {Array.from({ length: 8 }).map((_, i) => (
          <ProductSkeleton key={i} />
        ))}
      </div>
    );
  }

  return (
    <div className="grid grid-cols-1 gap-6 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
      {products.map((product) => (
        <ProductCard
          key={product.id}
          product={product}
          imageUrl={imageMap?.[product.id]}
          onAddToCart={onAddToCart ? () => onAddToCart(product.id) : undefined}
          onWishlist={onWishlist ? () => onWishlist(product.id) : undefined}
        />
      ))}
    </div>
  );
}
