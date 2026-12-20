<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import LogOutIcon from '@lucide/svelte/icons/log-out';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import { m } from '#lib/paraglide/messages.js';
	import AppearanceCard from '../appearance-card.svelte';
	import EngagementsCard from '../engagements-card.svelte';
	import LoansCard from '../loans-card.svelte';
	import PreferencesCard from '../preferences-card.svelte';
	import RequestsCard from '../requests-card.svelte';
	import SafeguardingCard from '../safeguarding-card.svelte';
	import type { PageProps } from './$types';

	/** Il profilo: i miei dati, le richieste, i prestiti, gli incarichi, le preferenze, l'aspetto, l'uscita
	 * (la famiglia ha la sua pagina). */
	let { data }: PageProps = $props();

	async function logout() {
		await leaveDevice(data.me);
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

{#each data.family.filter((f) => f.relation === 'self') as me (me.id)}
	<EngagementsCard person={me.id} />
{/each}

<RequestsCard />

<LoansCard family={data.family} />

<SafeguardingCard />

<PreferencesCard />

<AppearanceCard />

<Button variant="outline" class="w-full sm:w-auto sm:self-start" onclick={logout}>
	<LogOutIcon data-icon="inline-start" />
	{m.logout()}
</Button>
