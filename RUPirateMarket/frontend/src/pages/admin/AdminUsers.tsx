import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { usersApi } from '../../api';

export function AdminUsers() {
  const qc = useQueryClient();
  const { data: users } = useQuery({
    queryKey: ['admin-users'],
    queryFn: async () => (await usersApi.list()).data,
  });

  const update = useMutation({
    mutationFn: ({ id, name, is_active, role_id }: { id: string; name: string; is_active: boolean; role_id: number }) =>
      usersApi.update(id, { name, is_active, role_id }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin-users'] }),
  });

  const remove = useMutation({
    mutationFn: (id: string) => usersApi.delete(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['admin-users'] }),
  });

  return (
    <div>
      <h2 className="mb-6 text-2xl font-bold">User Management</h2>
      <div className="space-y-3">
        {users?.map((user) => (
          <div key={user.id} className="glass flex flex-wrap items-center justify-between gap-4 p-4">
            <div>
              <h3 className="font-semibold">{user.name}</h3>
              <p className="text-sm text-gray-400">{user.email}</p>
              <span className="mt-1 inline-block text-xs text-accent">{user.role}</span>
            </div>
            <div className="flex items-center gap-3">
              <select
                value={user.role === 'admin' ? 2 : 1}
                onChange={(e) => update.mutate({
                  id: user.id, name: user.name,
                  is_active: user.is_active, role_id: Number(e.target.value),
                })}
                className="input-field text-sm"
              >
                <option value={1}>User</option>
                <option value={2}>Admin</option>
              </select>
              <button
                onClick={() => update.mutate({
                  id: user.id, name: user.name,
                  is_active: !user.is_active, role_id: user.role === 'admin' ? 2 : 1,
                })}
                className={`btn-ghost py-2 text-sm ${user.is_active ? '' : 'text-red-400'}`}
              >
                {user.is_active ? 'Active' : 'Disabled'}
              </button>
              <button onClick={() => remove.mutate(user.id)} className="text-sm text-red-400">Delete</button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
