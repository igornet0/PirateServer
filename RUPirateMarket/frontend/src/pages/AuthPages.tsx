import { zodResolver } from '@hookform/resolvers/zod';
import { useMutation } from '@tanstack/react-query';
import { useForm } from 'react-hook-form';
import { Link, useNavigate } from 'react-router-dom';
import { z } from 'zod';
import { authApi } from '../api';
import { DisclaimerBanner } from '../components/DisclaimerBanner';
import { PageTransition } from '../components/PageTransition';
import { useAuthStore } from '../store/authStore';

const loginSchema = z.object({
  email: z.string().email(),
  password: z.string().min(1),
});

const registerSchema = z.object({
  name: z.string().min(2),
  email: z.string().email(),
  password: z.string().min(8),
});

export function LoginPage() {
  const navigate = useNavigate();
  const setAuth = useAuthStore((s) => s.setAuth);
  const { register, handleSubmit, formState: { errors } } = useForm<z.infer<typeof loginSchema>>({
    resolver: zodResolver(loginSchema),
    defaultValues: { email: 'user@tgmarket.demo', password: 'DemoAdmin123!' },
  });

  const login = useMutation({
    mutationFn: (data: z.infer<typeof loginSchema>) => authApi.login(data),
    onSuccess: (res) => {
      setAuth(res.data.token, res.data.user);
      navigate('/');
    },
  });

  return (
    <PageTransition>
      <div className="mx-auto flex min-h-[70vh] max-w-md flex-col justify-center px-4 py-12">
        <div className="mb-6"><DisclaimerBanner compact /></div>
        <div className="glass p-8">
          <h1 className="font-display mb-6 text-3xl font-bold">Sign In</h1>
          <form onSubmit={handleSubmit((d) => login.mutate(d))} className="space-y-4">
            <div>
              <input {...register('email')} type="email" placeholder="Email" className="input-field" />
              {errors.email && <p className="mt-1 text-sm text-red-400">{String(errors.email.message)}</p>}
            </div>
            <div>
              <input {...register('password')} type="password" placeholder="Password" className="input-field" />
              {errors.password && <p className="mt-1 text-sm text-red-400">{String(errors.password.message)}</p>}
            </div>
            {login.isError && <p className="text-sm text-red-400">Invalid credentials</p>}
            <button type="submit" disabled={login.isPending} className="btn-primary w-full">
              {login.isPending ? 'Signing in...' : 'Sign In'}
            </button>
          </form>
          <p className="mt-6 text-center text-sm text-gray-400">
            No account? <Link to="/register" className="text-accent hover:underline">Register</Link>
          </p>
          <p className="mt-4 text-center text-xs text-gray-500">
            Demo: user@tgmarket.demo / DemoAdmin123!
          </p>
        </div>
      </div>
    </PageTransition>
  );
}

export function RegisterPage() {
  const navigate = useNavigate();
  const setAuth = useAuthStore((s) => s.setAuth);
  const { register, handleSubmit, formState: { errors } } = useForm<z.infer<typeof registerSchema>>({
    resolver: zodResolver(registerSchema),
  });

  const registerMutation = useMutation({
    mutationFn: (data: z.infer<typeof registerSchema>) => authApi.register(data),
    onSuccess: (res) => {
      setAuth(res.data.token, res.data.user);
      navigate('/');
    },
  });

  return (
    <PageTransition>
      <div className="mx-auto flex min-h-[70vh] max-w-md flex-col justify-center px-4 py-12">
        <div className="mb-6"><DisclaimerBanner compact /></div>
        <div className="glass p-8">
          <h1 className="font-display mb-6 text-3xl font-bold">Create Account</h1>
          <form onSubmit={handleSubmit((d) => registerMutation.mutate(d))} className="space-y-4">
            <input {...register('name')} placeholder="Name" className="input-field" />
            {errors.name && <p className="text-sm text-red-400">{String(errors.name.message)}</p>}
            <input {...register('email')} type="email" placeholder="Email" className="input-field" />
            {errors.email && <p className="text-sm text-red-400">{String(errors.email.message)}</p>}
            <input {...register('password')} type="password" placeholder="Password (min 8)" className="input-field" />
            {errors.password && <p className="text-sm text-red-400">{String(errors.password.message)}</p>}
            <button type="submit" disabled={registerMutation.isPending} className="btn-primary w-full">
              {registerMutation.isPending ? 'Creating...' : 'Register'}
            </button>
          </form>
          <p className="mt-6 text-center text-sm text-gray-400">
            Have an account? <Link to="/login" className="text-accent hover:underline">Sign In</Link>
          </p>
        </div>
      </div>
    </PageTransition>
  );
}
