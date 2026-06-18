import { motion } from 'framer-motion';
import { Heart, ShoppingCart, Star } from 'lucide-react';
import { Link } from 'react-router-dom';
import type { Product } from '../types';

interface Props {
  product: Product;
  imageUrl?: string;
  onAddToCart?: () => void;
  onWishlist?: () => void;
}

export function ProductCard({ product, imageUrl, onAddToCart, onWishlist }: Props) {
  return (
    <motion.div
      layout
      initial={{ opacity: 0, y: 20 }}
      animate={{ opacity: 1, y: 0 }}
      className="glass-hover group overflow-hidden"
    >
      <Link to={`/product/${product.id}`} className="block">
        <div className="relative aspect-square overflow-hidden bg-white/5">
          {imageUrl ? (
            <img
              src={imageUrl}
              alt={product.name}
              className="h-full w-full object-cover transition-transform duration-500 group-hover:scale-110"
            />
          ) : (
            <div className="skeleton h-full w-full" />
          )}
          {product.is_new && (
            <span className="absolute left-3 top-3 rounded-full bg-accent px-3 py-1 text-xs font-semibold">
              NEW
            </span>
          )}
        </div>
      </Link>
      <div className="p-4">
        <Link to={`/product/${product.id}`}>
          <h3 className="font-display text-lg font-semibold transition-colors group-hover:text-accent">
            {product.name}
          </h3>
        </Link>
        <div className="mt-2 flex items-center gap-1 text-sm text-gray-400">
          <Star className="h-4 w-4 fill-accent text-accent" />
          <span>{product.rating}</span>
          <span>({product.review_count})</span>
        </div>
        <div className="mt-3 flex items-center justify-between">
          <span className="text-xl font-bold text-accent">${product.price}</span>
          <div className="flex gap-2">
            {onWishlist && (
              <button
                onClick={onWishlist}
                className="rounded-lg border border-white/10 p-2 transition-colors hover:border-accent/50 hover:text-accent"
                aria-label="Add to wishlist"
              >
                <Heart className="h-4 w-4" />
              </button>
            )}
            {onAddToCart && (
              <button
                onClick={onAddToCart}
                className="rounded-lg bg-accent/20 p-2 text-accent transition-colors hover:bg-accent hover:text-white"
                aria-label="Add to cart"
              >
                <ShoppingCart className="h-4 w-4" />
              </button>
            )}
          </div>
        </div>
      </div>
    </motion.div>
  );
}
