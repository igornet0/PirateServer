import { LayoutDashboard, Package, ShoppingBag, Tag, Users } from 'lucide-react';
import { NavLink, Outlet } from 'react-router-dom';
import { DisclaimerBanner } from '../components/DisclaimerBanner';

const links = [
  { to: '/admin', icon: LayoutDashboard, label: 'Dashboard', end: true },
  { to: '/admin/products', icon: Package, label: 'Products' },
  { to: '/admin/categories', icon: Tag, label: 'Categories' },
  { to: '/admin/orders', icon: ShoppingBag, label: 'Orders' },
  { to: '/admin/users', icon: Users, label: 'Users' },
];

export function AdminLayout() {
  return (
    <div className="mx-auto max-w-7xl px-4 py-8">
      <div className="mb-6">
        <DisclaimerBanner />
      </div>
      <h1 className="font-display mb-8 text-3xl font-bold">
        Admin <span className="text-accent">Panel</span>
      </h1>
      <div className="flex flex-col gap-8 lg:flex-row">
        <aside className="glass h-fit w-full shrink-0 p-4 lg:w-56">
          <nav className="flex flex-row gap-2 overflow-x-auto lg:flex-col lg:gap-1">
            {links.map(({ to, icon: Icon, label, end }) => (
              <NavLink
                key={to}
                to={to}
                end={end}
                className={({ isActive }) =>
                  `flex items-center gap-3 rounded-xl px-4 py-3 text-sm font-medium transition-colors ${
                    isActive ? 'bg-accent/20 text-accent' : 'text-gray-400 hover:bg-white/5 hover:text-white'
                  }`
                }
              >
                <Icon className="h-4 w-4" />
                {label}
              </NavLink>
            ))}
          </nav>
        </aside>
        <div className="flex-1">
          <Outlet />
        </div>
      </div>
    </div>
  );
}
