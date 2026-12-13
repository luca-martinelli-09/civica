<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import LogOutIcon from '@lucide/svelte/icons/log-out';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import { m } from '#lib/paraglide/messages.js';
	import EngagementsCard from '../engagements-card.svelte';
	import FamilyActions from '../family-actions.svelte';
	import LoansCard from '../loans-card.svelte';
	import PreferencesCard from '../preferences-card.svelte';
	import RequestsCard from '../requests-card.svelte';
	import SafeguardingCard from '../safeguarding-card.svelte';
	import type { PageProps } from './$types';

	/** Il profilo: la famiglia, le richieste, i prestiti, gli incarichi, le preferenze, l'uscita. */
	let { data }: PageProps = $props();

	async function logout() {
		await leaveDevice();
		await api('/auth/logout', { method: 'POST' });
		await goto(resolve('/login'));
	}
</script>

<svelte:head><title>{m.portal_nav_profile()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_profile()} description={data.me.email} />

<a
	href={resolve('/portale/dati')}
	class="flex min-h-16 items-center gap-3 rounded-xl bg-card px-5 py-3 text-card-foreground ring-1 ring-foreground/10 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring md:px-6"
>
	<span class="flex size-10 items-center justify-center rounded-full bg-primary/10 text-primary">
		<IdCardIcon class="size-5" aria-hidden="true" />
	</span>
	<span class="flex-1">
		<span class="block font-medium">{m.portal_data_title()}</span>
		<span class="text-sm text-muted-foreground">{m.portal_data_link_hint()}</span>
	</span>
	<ChevronRightIcon class="text-muted-foreground" aria-hidden="true" />
</a>

<section
	class="flex flex-col rounded-xl bg-card text-card-foreground ring-1 ring-foreground/10"
	aria-labelledby="famiglia"
>
	<h2 id="famiglia" class="px-5 pt-5 type-section md:px-6">{m.portal_family()}</h2>
	<ul class="flex flex-col divide-y py-2">
		{#each data.family as p (p.id)}
			<li>
				<a
					href={resolve('/portale/persona/[id]', { id: p.id })}
					class="flex min-h-16 items-center gap-3 px-5 py-3 outline-none hover:bg-muted/50 focus-visible:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset md:px-6"
				>
					<PersonAvatar person={p} size={40} />
					<span class="flex-1">
						<span class="block font-medium">{p.first_name} {p.last_name}</span>
						<span class="text-sm text-muted-foreground">
							{p.relation === 'self' ? m.portal_self() : m.portal_ward()}
						</span>
					</span>
					<ChevronRightIcon class="text-muted-foreground" aria-hidden="true" />
				</a>
				<a
					href="{resolve('/portale/dati')}?persona={p.id}"
					class="-mt-2 flex min-h-11 items-center gap-2 pr-5 pb-1 pl-[4.25rem] text-sm text-primary underline-offset-4 outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset md:pr-6 md:pl-[4.75rem]"
				>
					<IdCardIcon class="size-4" aria-hidden="true" />
					{p.relation === 'self' ? m.portal_data_title() : m.portal_data_of({ name: p.first_name })}
				</a>
			</li>
		{/each}
	</ul>
	<div class="border-t px-1 md:px-2"><FamilyActions family={data.family} /></div>
</section>

{#each data.family.filter((f) => f.relation === 'self') as me (me.id)}
	<EngagementsCard person={me.id} />
{/each}

<RequestsCard />

<LoansCard />

<SafeguardingCard />

<PreferencesCard />

<Button variant="outline" class="w-full sm:w-auto sm:self-start" onclick={logout}>
	<LogOutIcon data-icon="inline-start" />
	{m.logout()}
</Button>
