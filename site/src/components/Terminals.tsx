import { Plus, SquareTerminal } from 'lucide-react'
import type { ReactNode } from 'react'

import { Window } from './Window'

const Dim = ({ children }: { children: ReactNode }) => <span className="text-faint">{children}</span>
const Ok = ({ children }: { children: ReactNode }) => <span className="text-added">{children}</span>

const tabs = ['boutique-web', 'api-commandes', 'Ubuntu']

export function Terminals() {
  return (
    <Window title="NEXORA">
      <div className="flex h-10 items-center border-b border-line bg-subtle px-2 text-[13px]" aria-hidden>
        {tabs.map((name, i) => (
          <span key={name} className={`flex h-7 items-center gap-2 rounded px-2.5 ${i === 0 ? 'bg-active' : 'text-muted'}`}>
            <SquareTerminal size={14} strokeWidth={1.5} className="hidden sm:block" />
            {name}
          </span>
        ))}
        <Plus size={15} strokeWidth={1.5} className="ml-2 text-muted" />
      </div>
      <div className="grid font-mono text-xs leading-6 md:grid-cols-2 md:text-[13px]">
        <pre className="overflow-x-auto border-b border-line p-4 font-mono md:border-r md:border-b-0 md:p-5">
          <Dim>PS C:\travail\boutique-web&gt;</Dim> npm run dev{'\n\n'}
          {'  '}
          <Ok>VITE v8.4.4</Ok> <Dim>ready in</Dim> 312 ms{'\n\n'}
          {'  '}
          <Ok>➜</Ok> Local:   <span className="text-accent-fg">http://localhost:5173/</span>
          {'\n'}
          {'  '}
          <Dim>➜ Network: use --host to expose</Dim>
          {'\n\n'}
          <Dim>10:42:07</Dim> [vite] hmr update <Dim>/src/cart/store.ts</Dim>
        </pre>
        <pre className="overflow-x-auto p-4 font-mono md:p-5">
          <Ok>camille@PC</Ok> <span className="text-modified">/c/travail/boutique-web</span> <Dim>(feat/panier)</Dim>
          {'\n'}$ npm test{'\n\n'}
          {' '}
          <Ok>✓</Ok> tests/cart.test.ts <Dim>(6 tests)</Dim> 14ms{'\n'}
          {' '}
          <Ok>✓</Ok> tests/checkout.test.ts <Dim>(11 tests)</Dim> 32ms{'\n\n'}
          {' '}
          <Dim>Test Files</Dim> <Ok>2 passed</Ok> (2){'\n'}
          {'      '}
          <Dim>Tests</Dim> <Ok>17 passed</Ok> (17)
        </pre>
      </div>
    </Window>
  )
}
