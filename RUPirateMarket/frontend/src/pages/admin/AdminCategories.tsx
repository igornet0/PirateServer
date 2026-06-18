import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { categoriesApi } from '../../api';

export function AdminCategories() {
  const qc = useQueryClient();
  const [form, setForm] = useState({ name: '', description: '', image_url: '' });
  const [editing, setEditing] = useState<string | null>(null);

  const { data: categories } = useQuery({
    queryKey: ['categories'],
    queryFn: async () => (await categoriesApi.list()).data,
  });

  const create = useMutation({
    mutationFn: () => categoriesApi.create(form),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['categories'] }); setForm({ name: '', description: '', image_url: '' }); },
  });

  const update = useMutation({
    mutationFn: (id: string) => categoriesApi.update(id, form),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['categories'] }); setEditing(null); },
  });

  const remove = useMutation({
    mutationFn: (id: string) => categoriesApi.delete(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['categories'] }),
  });

  return (
    <div>
      <h2 className="mb-6 text-2xl font-bold">Category Management</h2>
      <form
        onSubmit={(e) => { e.preventDefault(); editing ? update.mutate(editing) : create.mutate(); }}
        className="glass mb-8 space-y-4 p-6"
      >
        <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Name" className="input-field" />
        <input value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} placeholder="Description" className="input-field" />
        <input value={form.image_url} onChange={(e) => setForm({ ...form, image_url: e.target.value })} placeholder="Image URL" className="input-field" />
        <button type="submit" className="btn-primary">{editing ? 'Update' : 'Create'}</button>
      </form>
      <div className="space-y-3">
        {categories?.map((c) => (
          <div key={c.id} className="glass flex items-center justify-between p-4">
            <div>
              <h3 className="font-semibold">{c.name}</h3>
              <p className="text-sm text-gray-400">{c.slug}</p>
            </div>
            <div className="flex gap-2">
              <button onClick={() => { setEditing(c.id); setForm({ name: c.name, description: c.description || '', image_url: c.image_url || '' }); }} className="btn-ghost py-2 text-sm">Edit</button>
              <button onClick={() => remove.mutate(c.id)} className="text-sm text-red-400">Delete</button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
