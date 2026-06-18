export function ProductSkeleton() {
  return (
    <div className="glass overflow-hidden">
      <div className="skeleton aspect-square" />
      <div className="space-y-3 p-4">
        <div className="skeleton h-5 w-3/4" />
        <div className="skeleton h-4 w-1/2" />
        <div className="skeleton h-6 w-1/3" />
      </div>
    </div>
  );
}

export function PageSkeleton() {
  return (
    <div className="space-y-6">
      <div className="skeleton h-12 w-1/3" />
      <div className="skeleton h-64 w-full" />
    </div>
  );
}
