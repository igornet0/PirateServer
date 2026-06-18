import { Link } from 'react-router-dom';
import { DisclaimerBanner } from '../components/DisclaimerBanner';

export function Footer() {
  return (
    <footer className="mt-16 border-t border-white/10 bg-black/50">
      <div className="mx-auto max-w-7xl px-4 py-12">
        <div className="mb-8">
          <DisclaimerBanner />
        </div>
        <div className="grid gap-8 md:grid-cols-4">
          <div>
            <h3 className="font-display text-xl font-bold">
              TG<span className="text-accent">Market</span>
            </h3>
            <p className="mt-2 text-sm text-gray-400">
              Premium demo marketplace showcasing modern e-commerce UX.
            </p>
          </div>
          <div>
            <h4 className="mb-3 font-semibold">Shop</h4>
            <ul className="space-y-2 text-sm text-gray-400">
              <li><Link to="/catalog" className="hover:text-accent">Catalog</Link></li>
              <li><Link to="/catalog?featured=true" className="hover:text-accent">Featured</Link></li>
              <li><Link to="/catalog?trending=true" className="hover:text-accent">Trending</Link></li>
            </ul>
          </div>
          <div>
            <h4 className="mb-3 font-semibold">Account</h4>
            <ul className="space-y-2 text-sm text-gray-400">
              <li><Link to="/login" className="hover:text-accent">Login</Link></li>
              <li><Link to="/register" className="hover:text-accent">Register</Link></li>
              <li><Link to="/profile" className="hover:text-accent">Profile</Link></li>
            </ul>
          </div>
          <div>
            <h4 className="mb-3 font-semibold">API</h4>
            <ul className="space-y-2 text-sm text-gray-400">
              <li>
                <a href="/api-docs/openapi.json" target="_blank" rel="noreferrer" className="hover:text-accent">
                  OpenAPI Spec
                </a>
              </li>
            </ul>
          </div>
        </div>
        <p className="mt-8 text-center text-xs text-gray-500">
          © {new Date().getFullYear()} TGMarket Demo. All rights reserved. No real transactions.
        </p>
      </div>
    </footer>
  );
}
