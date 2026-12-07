// Who added a recipe: household members from the server sign-in, or the
// other devices paired over Wi-Fi (their recipes have owner "device:<id>").

import { sync } from './sync.svelte';
import { lan } from './lan.svelte';

/** Other people (or devices) recipes can come from. */
export function others(): { id: string; name: string }[] {
  const server = (sync.status?.signed_in ? sync.status.household : [])
    .filter((u) => u.email !== sync.status?.email)
    .map((u) => ({ id: u.email, name: u.name || u.email }));
  const devices = (lan.status?.paired ? lan.status.peers : []).map((p) => ({ id: `device:${p.id}`, name: p.name }));
  return [...server, ...devices];
}

/** "You", or the person's first name (a device's name as given). */
export function ownerName(owner: string | null | undefined): string {
  if (!owner) return '';
  if (owner === sync.status?.email || owner === lan.status?.me) return 'You';
  const o = others().find((x) => x.id === owner);
  if (!o) return '';
  return owner.startsWith('device:') ? o.name : o.name.split(/[ @]/)[0];
}

/** "Added by …" text, only when there's someone else it could have been. */
export function addedBy(owner: string | null | undefined): string {
  return others().length ? ownerName(owner) : '';
}
