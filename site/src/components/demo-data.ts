export interface DiffLine {
  kind: ' ' | '+' | '-'
  text: string
}
export interface DemoFile {
  path: string
  lines: DiffLine[]
}
export interface DemoCommit {
  subject: string
  author: string
}
export interface DemoRepo {
  name: string
  owner: string
  branches: string[]
  files: DemoFile[]
  history: DemoCommit[]
}

const diff = (text: string): DiffLine[] =>
  text
    .replace(/^\n|\n$/g, '')
    .split('\n')
    .map((l) => ({ kind: (l[0] ?? ' ') as DiffLine['kind'], text: l.slice(1) }))

export const repos: DemoRepo[] = [
  {
    name: 'boutique-web',
    owner: 'atelier-nord',
    branches: ['feat/panier', 'main'],
    files: [
      {
        path: 'src/cart/store.ts',
        lines: diff(`
 import { create } from 'zustand'
+import { persist } from 'zustand/middleware'
 
-export const useCart = create<Cart>((set) => ({
-  items: [],
-  add: (item) => set((s) => ({ items: [...s.items, item] })),
-}))
+export const useCart = create<Cart>()(
+  persist(
+    (set) => ({
+      items: [],
+      add: (item) => set((s) => ({ items: [...s.items, item] })),
+      clear: () => set({ items: [] }),
+    }),
+    { name: 'cart', version: 1 },
+  ),
+)`),
      },
      {
        path: 'src/cart/CartButton.tsx',
        lines: diff(`
 export function CartButton() {
-  const items = useCart((s) => s.items)
+  const count = useCart((s) => s.items.length)
   return (
     <Link to="/cart" className="cart">
       <Bag aria-hidden />
-      {items.length}
+      {count > 0 && <span className="badge">{count}</span>}
     </Link>
   )
 }`),
      },
      {
        path: 'tests/cart.test.ts',
        lines: diff(`
 describe('cart', () => {
+  it('survives a reload', () => {
+    useCart.getState().add(lamp)
+    reload()
+    expect(useCart.getState().items).toEqual([lamp])
+  })
+
   it('adds an item', () => {`),
      },
    ],
    history: [
      { subject: 'feat(cart): show the total', author: 'Camille Roux' },
      { subject: 'fix(checkout): round to the cent', author: 'Noah Petit' },
      { subject: 'chore: update dependencies', author: 'Camille Roux' },
    ],
  },
  {
    name: 'api-commandes',
    owner: 'atelier-nord',
    branches: ['main', 'fix/timeouts'],
    files: [
      {
        path: 'src/routes/orders.rs',
        lines: diff(`
 pub async fn list(State(db): State<Db>, page: Page) -> Result<Json<Vec<Order>>> {
-    let orders = db.orders().all().await?;
+    let orders = db
+        .orders()
+        .page(page.number, page.size.min(100))
+        .await?;
     Ok(Json(orders))
 }`),
      },
      {
        path: 'Cargo.toml',
        lines: diff(`
 [dependencies]
-axum = "0.8.1"
+axum = "0.8.4"
 serde = { version = "1", features = ["derive"] }`),
      },
    ],
    history: [
      { subject: 'feat(orders): filter by status', author: 'Noah Petit' },
      { subject: 'perf(db): index the customer column', author: 'Inès Moreau' },
    ],
  },
  {
    name: 'carnet-mobile',
    owner: 'ines-moreau',
    branches: ['main'],
    files: [
      {
        path: 'lib/sync/queue.dart',
        lines: diff(`
 Future<void> flush() async {
-  for (final note in pending) {
-    await api.save(note);
-  }
+  await Future.wait(pending.map(api.save));
+  pending.clear();
 }`),
      },
    ],
    history: [
      { subject: 'feat(editor): keep the cursor position', author: 'Inès Moreau' },
      { subject: 'fix(sync): retry when offline', author: 'Inès Moreau' },
    ],
  },
]
