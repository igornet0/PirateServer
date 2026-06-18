import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { categoriesApi, productsApi } from '../../api';
import type { Product } from '../../types';

export function AdminProducts() {
  const qc = useQueryClient();
  const [editing, setEditing] = useState<string | null>(null);
  const [form, setForm] = useState({
    name: '', description: '', price: '', category_id: '', stock: '0',
    featured: false, trending: false, is_new: true, image_urls: '',
  });

  const { data: products } = useQuery({
    queryKey: ['admin-products'],
    queryFn: async () => (await productsApi.list({ per_page: 100 })).data,
  });

  const { data: categories } = useQuery({
    queryKey: ['categories'],
    queryFn: async () => (await categoriesApi.list()).data,
  });

  const create = useMutation({
    mutationFn: () => productsApi.create({
      ...form,
      price: form.price,
      stock: Number(form.stock),
      image_urls: form.image_urls ? form.image_urls.split(',').map((s) => s.trim()) : [],
    }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['admin-products'] }); resetForm(); },
  });

  const update = useMutation({
    mutationFn: (id: string) => productsApi.update(id, {
      name: form.name, description: form.description,
      price: form.price, category_id: form.category_id,
      stock: Number(form.stock), featured: form.featured, trending: form.trending, is_new: form.is_new,
    }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['admin-products'] }); setEditing(null); resetForm(); },
  });

  const remove = useMutation({
    mutationFn: (id: string) => productsApi.delete(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin-products'] }),
  });

  const resetForm = () => setForm({
    name: '', description: '', price: '', category_id: categories?.[0]?.id || '',
    stock: '0', featured: false, trending: false, is_new: true, image_urls: '',
  });

  const startEdit = (p: Product) => {
    setEditing(p.id);
    setForm({
      name: p.name, description: p.description, price: p.price,
      category_id: p.category_id, stock: String(p.stock),
      featured: p.featured, trending: p.trending, is_new: p.is_new, image_urls: '',
    });
  };

  return (
    <div>
      <h2 className="mb-6 text-2xl font-bold">Product Management</h2>
      <form
        onSubmit={(e) => { e.preventDefault(); editing ? update.mutate(editing) : create.mutate(); }}
        className="glass mb-8 space-y-4 p-6"
      >
        <h3 className="font-semibold">{editing ? 'Edit Product' : 'Create Product'}</h3>
        <div className="grid gap-4 md:grid-cols-2">
          <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Name" className="input-field" />
          <input value={form.price} onChange={(e) => setForm({ ...form, price: e.target.value })} placeholder="Price" className="input-field" />
          <select value={form.category_id} onChange={(e) => setForm({ ...form, category_id: e.target.value })} className="input-field">
            {categories?.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
          </select>
          <input value={form.stock} onChange={(e) => setForm({ ...form, stock: e.target.value })} placeholder="Stock" className="input-field" />
        </div>
        <textarea value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} placeholder="Description" className="input-field" rows={3} />
        {!editing && (
          <input value={form.image_urls} onChange={(e) => setForm({ ...form, image_urls: e.target.value })} placeholder="Image URLs (comma separated)" className="input-field" />
        )}
        <div className="flex gap-4">
          <label className="flex items-center gap-2"><input type="checkbox" checked={form.featured} onChange={(e) => setForm({ ...form, featured: e.target.checked })} /> Featured</label>
          <label className="flex items-center gap-2"><input type="checkbox" checked={form.trending} onChange={(e) => setForm({ ...form, trending: e.target.checked })} /> Trending</label>
          <label className="flex items-center gap-2"><input type="checkbox" checked={form.is_new} onChange={(e) => setForm({ ...form, is_new: e.target.checked })} /> New</label>
        </div>
        <div className="flex gap-3">
          <button type="submit" className="btn-primary">{editing ? 'Update' : 'Create'}</button>
          {editing && <button type="button" onClick={() => { setEditing(null); resetForm(); }} className="btn-ghost">Cancel</button>}
        </div>
      </form>

      <div className="space-y-3">
        {products?.items.map((p) => (
          <div key={p.id} className="glass flex items-center justify-between p-4">
            <div>
              <h3 className="font-semibold">{p.name}</h3>
              <p className="text-sm text-gray-400">${p.price} · Stock: {p.stock}</p>
            </div>
            <div className="flex gap-2">
              <button onClick={() => startEdit(p)} className="btn-ghost py-2 text-sm">Edit</button>
              <button onClick={() => remove.mutate(p.id)} className="rounded-lg px-4 py-2 text-sm text-red-400 hover:bg-red-400/10">Delete</button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
