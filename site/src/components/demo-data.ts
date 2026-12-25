export interface DiffLine {
  kind: ' ' | '+' | '-'
  text: string
}
export interface DemoFile {
  path: string
  lines: DiffLine[]
}
export interface DemoRepo {
  name: string
  owner: string
  /** Its folder, and the cable of the picture it comes by. */
  place: string
  drive: number
  branch: string
  /** The commit suggested in the terminal. */
  subject: string
  /** Its second terminal. */
  server: string
  log: string[]
  files: DemoFile[]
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
    place: 'C:\\travail',
    drive: 1,
    branch: 'feat/panier',
    subject: 'feat(cart): keep the cart',
    server: 'npm run dev',
    log: ['[vite] hmr update /src/cart/store.ts', '[vite] hmr update /src/cart/CartButton.tsx', '[vite] page reload /cart'],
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
  },
  {
    name: 'api-commandes',
    owner: 'atelier-nord',
    place: 'C:\\travail',
    drive: 1,
    branch: 'main',
    subject: 'perf(orders): read by page',
    server: 'cargo watch',
    log: ['GET /orders?page=2 200 in 3 ms', 'POST /orders 201 in 11 ms', 'GET /orders/4182 200 in 2 ms'],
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
  },
  {
    name: 'carnet-mobile',
    owner: 'ines-moreau',
    place: 'D:\\perso',
    drive: 0,
    branch: 'main',
    subject: 'fix(sync): send notes together',
    server: 'flutter run',
    log: ['sync: 4 notes in 212 ms', 'sync: 1 note in 87 ms', 'sync: nothing to send'],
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
  },
]

/** The last `count` lines written by the server of a project, one every three seconds of its clock. */
export function serverLines(repo: number, tick: number, count: number): string[] {
  const { log } = repos[repo]
  const last = tick * 3 + repo
  return Array.from({ length: Math.min(count, tick) }, (_, i) => {
    const n = tick - Math.min(count, tick) + 1 + i
    const seconds = last - (tick - n) * 3
    const two = (v: number) => String(v).padStart(2, '0')
    return `10:${two((42 + Math.floor(seconds / 60)) % 60)}:${two(seconds % 60)}  ${log[(n + repo) % log.length]}`
  })
}
