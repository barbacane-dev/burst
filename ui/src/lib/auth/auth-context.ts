import { createContext } from "react";
import type { User } from "../api/types";
import type { AuthTokens } from "./local";

export interface AuthState {
  user: User | null;
  isLoading: boolean;
  /** Signs in with a Burst account; its refresh token becomes the cookie. */
  login: (username: string, password: string) => Promise<void>;
  /** Signs in with an identity provider's access token. */
  loginWithToken: (token: string) => Promise<void>;
  /** Starts the Burst session a sign-in or bootstrap returned. */
  startLocalSession: (tokens: AuthTokens) => Promise<void>;
  logout: () => void;
  /** Replaces the signed-in user, as returned by a profile or status update. */
  updateUser: (user: User) => void;
}

export const AuthContext = createContext<AuthState | null>(null);
