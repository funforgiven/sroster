import { createRoot } from "react-dom/client"
import { createRootRoute, createRoute, createRouter, Link, Outlet, RouterProvider } from "@tanstack/react-router"
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query"
import { useState } from "react"
import { Button, buttonVariants } from "./components/ui/button"
import { api, post, type Session } from "./lib/api"
import { useLiveRoster } from "./lib/live"
import { CharacterView, PartyView } from "./roster"
import "./app.css"

const queries = new QueryClient({defaultOptions:{queries:{retry:false,staleTime:3000}}})
function Layout() {
  const session=useQuery({queryKey:["session"],queryFn:()=>api<Session>("/api/session")})
  const user=session.data?.user
  const online=useLiveRoster(!!user)
  const [failure,setFailure]=useState("")
  async function signOut() {
    try {await post("/auth/logout",session.data!.csrf_token!); queries.clear(); location.assign("/")}
    catch(e){setFailure((e as Error).message)}
  }
  return <><header><div className="bar"><Link to="/" className="brand"><span className="mark" aria-hidden="true">S</span>Sroster</Link>
    {user && <><nav aria-label="Main"><Link to="/">Roster</Link></nav><div className="user">
      <span className={online?"online":"muted"}>{online?"Live":"Connecting"}</span><span>{user.name}</span><Button variant="outline" onClick={signOut}>Sign out</Button>
    </div></>}
  </div></header><main>{failure && <p role="alert">{failure}</p>}
    {session.isPending ? <p role="status">Opening Sroster…</p> : session.isError ? <p role="alert">{session.error.message}</p> :
    user ? <Outlet/> : <section className="intro"><p className="eyebrow">Silkroad Online</p><h1>Party roster</h1>
      <p>Sign in to see your characters, follow their progress, and connect your phBot installations.</p>
      <a className={buttonVariants()} href="/auth/login">Sign in with ZITADEL</a></section>}
  </main></>
}
const root=createRootRoute({component:Layout})
const party=createRoute({getParentRoute:()=>root,path:"/",component:PartyView})
const character=createRoute({getParentRoute:()=>root,path:"/characters/$id",component:()=> <CharacterView id={character.useParams().id}/>})
const router=createRouter({routeTree:root.addChildren([party,character])})
declare module "@tanstack/react-router" {interface Register {router:typeof router}}
createRoot(document.getElementById("root")!).render(<QueryClientProvider client={queries}><RouterProvider router={router}/></QueryClientProvider>)
