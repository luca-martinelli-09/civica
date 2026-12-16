<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { resolve } from '$app/paths';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FamilyAvatar from '../family-avatar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { countryName, flag } from '#lib/countries.js';
	import { customValue, portalLists } from '#lib/custom-fields.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import PreferencesCard from '../preferences-card.svelte';
	import AccessCard from './access-card.svelte';
	import ConsentsCard from './consents-card.svelte';
	import ContactsCard from './contacts-card.svelte';
	import type { PageProps } from './$types';

	/** «I miei dati»: anagrafica, contatti, indirizzo, consensi e accesso, per sé e per i figli. */
	let { data }: PageProps = $props();
	const p = $derived(data.profile);
	const self = $derived(p?.person.relation === 'self');
	const name = $derived(p ? `${p.person.first_name} ${p.person.last_name}` : '');

	const edit = $derived(p ? `${resolve('/portale/dati/modifica')}?persona=${p.person.id}` : '');

	const custom = $derived(data.custom);
	const lists = $derived(custom ? portalLists(custom.groups) : []);

	const country = (code?: string | null) => (code ? `${flag(code)} ${countryName(code)}` : null);

	const pill =
		'flex min-h-11 shrink-0 items-center gap-2 rounded-full border px-3 pl-1.5 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring';
</script>

<svelte:head><title>{m.portal_data_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.portal_data_title()}
	description={m.portal_data_description()}
	crumbs={[{ label: m.portal_nav_profile(), href: resolve('/portale/profilo') }]}
>
	{#if p?.editable}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<Button href={edit}>
			<PencilIcon data-icon="inline-start" />
			{m.portal_data_edit()}
		</Button>
	{/if}
</PageHeader>

{#if data.family.length > 1}
	<nav aria-label={m.portal_data_who()} class="tabs-scroll flex gap-2">
		{#each data.family as f (f.id)}
			{@const on = f.id === p?.person.id}
			<a
				href="{resolve('/portale/dati')}?persona={f.id}"
				class={cn(
					pill,
					on ? 'border-primary bg-primary text-primary-foreground' : 'bg-card hover:bg-muted'
				)}
				aria-current={on ? 'page' : undefined}
				data-sveltekit-noscroll
			>
				<FamilyAvatar person={f} family={data.family} size={30} />
				{f.first_name}
			</a>
		{/each}
	</nav>
{/if}

{#if p}
	<PageSection title={self ? m.portal_data_identity() : name}>
		{#snippet description()}{p.editable
				? m.portal_data_identity_edit_hint()
				: m.portal_data_identity_hint()}{/snippet}
		<DescList
			items={[
				{ label: m.person_first_name(), value: p.person.first_name },
				{ label: m.person_last_name(), value: p.person.last_name },
				{ label: m.person_birth_date(), value: p.birth_date ? date(p.birth_date) : null },
				{
					label: m.person_sex(),
					value: p.sex === 'F' ? m.person_sex_f() : p.sex === 'M' ? m.person_sex_m() : null
				},
				{ label: m.person_birth_place(), value: p.birth_place },
				{ label: m.people_tax_code(), value: p.tax_code },
				{ label: m.person_birth_country(), value: country(p.birth_country) },
				{ label: m.person_citizenship(), value: country(p.citizenship) }
			]}
		/>
	</PageSection>

	{#if !p.editable}
		<p class="rounded-lg bg-muted px-4 py-3 text-sm">{m.portal_data_readonly({ name })}</p>
	{/if}

	<ContactsCard profile={p} />

	<PageSection title={m.portal_data_address()}>
		<DescList
			items={[
				{ label: m.person_street(), value: p.street },
				{ label: m.person_postal_code(), value: p.postal_code },
				{ label: m.people_city(), value: p.city },
				{ label: m.person_province(), value: p.province },
				{
					label: m.person_country(),
					value: country(p.country)
				}
			]}
		/>
	</PageSection>

	{#each custom?.groups ?? [] as g (g.id)}
		<PageSection title={g.name}>
			<DescList
				items={g.fields.map((f) => ({
					label: f.label,
					value: customValue(f, custom?.values[f.key], lists)
				}))}
			/>
		</PageSection>
	{/each}

	<div id="consensi" class="scroll-mt-20"><ConsentsCard profile={p} /></div>

	{#if self}
		<AccessCard me={data.me} profile={p} />

		<PreferencesCard />
	{/if}
{/if}
