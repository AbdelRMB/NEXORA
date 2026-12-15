import { QueryClientProvider } from "@tanstack/react-query";
import { type AnyRouter, RouterProvider } from "@tanstack/react-router";
import { useEffect, useState } from "react";

import { createQueryClient } from "@/shared/lib/query-client";
import { bindAppearance } from "@/shared/theme/appearance";
import { TooltipProvider } from "@/shared/ui";

export function App({ router }: { router: AnyRouter }) {
  const [queryClient] = useState(createQueryClient);
  useEffect(() => bindAppearance(), []);
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <RouterProvider router={router} />
      </TooltipProvider>
    </QueryClientProvider>
  );
}
