import { useQuery } from "@tanstack/react-query";
import { apiGet } from "./api";
import { getAuthSessionId } from "./auth";

// Refresh on return and after message actions, without keeping idle sessions alive.
export function useUnreadMessages() {
  return useQuery({
    queryKey: ["message-unread", getAuthSessionId()],
    queryFn: ({ signal }) => apiGet<{ unread: number }>("/api/admin/my/message/unread", undefined, signal),
    staleTime: 60_000,
    refetchOnWindowFocus: true,
  });
}
