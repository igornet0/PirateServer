import { useQuery } from '@tanstack/react-query';
import {
  Bell,
  Heart,
  LayoutDashboard,
  Menu,
  Moon,
  Search,
  ShoppingCart,
  Sun,
  User,
  X,
} from 'lucide-react';
import { useState } from 'react';
import { Link, NavLink } from 'react-router-dom';
import { cartApi, notificationsApi } from '../api';
import { DisclaimerBanner } from '../components/DisclaimerBanner';
import { useAuthStore } from '../store/authStore';
import { useCartStore } from '../store/cartStore';
import { useThemeStore } from '../store/themeStore';

const navLinkClass = ({ isActive }: { isActive: boolean }) =>
  `text-sm font-medium transition-colors hover:text-accent ${isActive ? 'text-accent' : 'text-gray-300'}`;

export function Header() {
  const [mobileOpen, setMobileOpen] = useState(false);
  const { token, user, logout, isAdmin } = useAuthStore();
  const { theme, toggle } = useThemeStore();
  const itemCount = useCartStore((s) => s.itemCount);

  useQuery({
    queryKey: ['cart'],
    queryFn: async () => {
      const { data } = await cartApi.list();
      useCartStore.getState().setItemCount(data.reduce((s, i) => s + i.quantity, 0));
      return data;
    },
    enabled: !!token,
  });

  const { data: notifications } = useQuery({
    queryKey: ['notifications'],
    queryFn: async () => (await notificationsApi.list()).data,
    enabled: !!token,
  });

  const unread = notifications?.filter((n) => !n.is_read).length ?? 0;

  return (
    <header className="sticky top-0 z-50 border-b border-white/10 bg-black/80 backdrop-blur-xl">
      <div className="border-b border-accent/20 bg-accent/5 px-4 py-2">
        <DisclaimerBanner compact />
      </div>
      <div className="mx-auto flex max-w-7xl items-center justify-between gap-4 px-4 py-4">
        <Link to="/" className="font-display text-2xl font-bold tracking-tight">
          TG<span className="text-accent">Market</span>
        </Link>

        <nav className="hidden items-center gap-8 md:flex">
          <NavLink to="/" className={navLinkClass} end>
            Home
          </NavLink>
          <NavLink to="/catalog" className={navLinkClass}>
            Catalog
          </NavLink>
          {isAdmin() && (
            <NavLink to="/admin" className={navLinkClass}>
              Admin
            </NavLink>
          )}
        </nav>

        <div className="hidden items-center gap-3 md:flex">
          <Link to="/catalog" className="rounded-lg p-2 hover:bg-white/5" aria-label="Search">
            <Search className="h-5 w-5" />
          </Link>
          <button onClick={toggle} className="rounded-lg p-2 hover:bg-white/5" aria-label="Toggle theme">
            {theme === 'dark' ? <Sun className="h-5 w-5" /> : <Moon className="h-5 w-5" />}
          </button>
          {token && (
            <>
              <Link to="/wishlist" className="rounded-lg p-2 hover:bg-white/5">
                <Heart className="h-5 w-5" />
              </Link>
              <Link to="/profile" className="relative rounded-lg p-2 hover:bg-white/5">
                <Bell className="h-5 w-5" />
                {unread > 0 && (
                  <span className="absolute -right-1 -top-1 flex h-4 w-4 items-center justify-center rounded-full bg-accent text-[10px] font-bold">
                    {unread}
                  </span>
                )}
              </Link>
            </>
          )}
          <Link to="/cart" className="relative rounded-lg p-2 hover:bg-white/5">
            <ShoppingCart className="h-5 w-5" />
            {itemCount > 0 && (
              <span className="absolute -right-1 -top-1 flex h-4 w-4 items-center justify-center rounded-full bg-accent text-[10px] font-bold">
                {itemCount}
              </span>
            )}
          </Link>
          {token ? (
            <div className="flex items-center gap-3">
              <Link to="/profile" className="btn-ghost py-2 text-sm">
                <User className="h-4 w-4" />
                {user?.name}
              </Link>
              <button onClick={logout} className="text-sm text-gray-400 hover:text-accent">
                Logout
              </button>
            </div>
          ) : (
            <Link to="/login" className="btn-primary py-2 text-sm">
              Sign In
            </Link>
          )}
        </div>

        <button className="md:hidden" onClick={() => setMobileOpen(!mobileOpen)}>
          {mobileOpen ? <X /> : <Menu />}
        </button>
      </div>

      {mobileOpen && (
        <nav className="border-t border-white/10 px-4 py-4 md:hidden">
          <div className="flex flex-col gap-4">
            <NavLink to="/" onClick={() => setMobileOpen(false)}>Home</NavLink>
            <NavLink to="/catalog" onClick={() => setMobileOpen(false)}>Catalog</NavLink>
            <NavLink to="/cart" onClick={() => setMobileOpen(false)}>Cart</NavLink>
            {isAdmin() && (
              <NavLink to="/admin" onClick={() => setMobileOpen(false)}>
                <LayoutDashboard className="inline h-4 w-4" /> Admin
              </NavLink>
            )}
            {!token && <Link to="/login" onClick={() => setMobileOpen(false)}>Sign In</Link>}
          </div>
        </nav>
      )}
    </header>
  );
}
