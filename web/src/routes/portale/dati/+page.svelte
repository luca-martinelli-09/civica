<script lang="ts">
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { resolve } from '$app/paths';
	import Choice from '#lib/components/app/choice.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { chooseLanguage, languageNames } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, locales } from '#lib/paraglide/runtime.js';
	import { cn } from '#lib/utils.js';
	import PreferencesCard from '../preferences-card.svelte';
	import ConsentsCard from './consents-card.svelte';
	import ContactsCard from './contacts-card.svelte';
	import { saveProfile } from './profile.js';
	import type { PageProps } from './$types';

	/** «I miei dati»: anagrafica, contatti, indirizzo, consensi e accesso, per sé e per i figli. */
	let { data }: PageProps = $props();
	const p = $derived(data.profile);
	const self = $derived(p?.person.relation === 'self');
	const name = $derived(p ? `${p.person.first_name} ${p.person.last_name}` : '');

	let addressOpen = $state(false);
	let address = $state({ street: '', postal_code: '', city: '', province: '', country: '' });
	function editAddress() {
		if (!p) return;
		address = {
			street: p.street ?? '',
			postal_code: p.postal_code ?? '',
			city: p.city ?? '',
			province: p.province ?? '',
			country: p.country
		};
		addressOpen = true;
	}

	let locale = $state(getLocale());

	const pill =
		'flex min-h-11 shrink-0 items-center gap-2 rounded-full border px-3 pl-1.5 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring';
</script>

<svelte:head><title>{m.portal_data_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.portal_data_title()}
	description={m.portal_data_description()}
	crumbs={[{ label: m.portal_nav_profile(), href: resolve('/portale/profilo') }]}
/>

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
				<PersonAvatar person={f} size={30} />
				{f.first_name}
			</a>
		{/each}
	</nav>
{/if}

{#if p}
	<PageSection title={self ? m.portal_data_identity() : name}>
		{#snippet description()}{m.portal_data_identity_hint()}{/snippet}
		<DescList
			items={[
				{ label: m.person_first_name(), value: p.person.first_name },
				{ label: m.person_last_name(), value: p.person.last_name },
				{ label: m.person_birth_date(), value: p.birth_date ? date(p.birth_date) : null },
				{ label: m.person_birth_place(), value: p.birth_place },
				{ label: m.people_tax_code(), value: p.tax_code },
				{ label: m.person_citizenship(), value: p.citizenship }
			]}
		/>
	</PageSection>

	{#if !p.editable}
		<p class="rounded-lg bg-muted px-4 py-3 text-sm">{m.portal_data_readonly({ name })}</p>
	{/if}

	<ContactsCard profile={p} />

	<PageSection title={m.portal_data_address()}>
		{#snippet action()}
			{#if p.editable}
				<Button variant="outline" size="sm" onclick={editAddress}>
					<PencilIcon data-icon="inline-start" />
					{m.edit()}
				</Button>
			{/if}
		{/snippet}
		<DescList
			items={[
				{ label: m.person_street(), value: p.street },
				{ label: m.person_postal_code(), value: p.postal_code },
				{ label: m.people_city(), value: p.city },
				{ label: m.person_province(), value: p.province },
				{ label: m.person_country(), value: p.country }
			]}
		/>
	</PageSection>

	<ConsentsCard profile={p} />

	{#if self}
		<PageSection title={m.portal_data_access()}>
			<DescList items={[{ label: m.portal_data_access_email(), value: data.me.email }]} />
			<Field.Field>
				<Field.FieldLabel for="dati-lingua">{m.language()}</Field.FieldLabel>
				<Choice
					id="dati-lingua"
					items={locales.map((l) => ({ value: l, label: languageNames[l] }))}
					bind:value={locale}
					onchange={(l) => chooseLanguage(l)}
				/>
			</Field.Field>
			<div class="flex flex-col gap-1">
				<Button variant="outline" class="self-start" href={resolve('/password-dimenticata')}>
					<KeyRoundIcon data-icon="inline-start" />
					{m.portal_data_password()}
				</Button>
				<p class="text-sm text-muted-foreground">{m.portal_data_password_hint()}</p>
			</div>
		</PageSection>

		<PreferencesCard />
	{/if}

	<FormDialog
		bind:open={addressOpen}
		title={m.portal_data_address_edit()}
		onsubmit={() => saveProfile(p, address)}
	>
		<Field.FieldGroup>
			<Field.Field>
				<Field.FieldLabel for="dati-street">{m.person_street()}</Field.FieldLabel>
				<Input id="dati-street" autocomplete="street-address" bind:value={address.street} />
			</Field.Field>
			<div class="grid grid-cols-[1fr_2fr] gap-3">
				<Field.Field>
					<Field.FieldLabel for="dati-postal-code">{m.person_postal_code()}</Field.FieldLabel>
					<Input
						id="dati-postal-code"
						autocomplete="postal-code"
						inputmode="numeric"
						bind:value={address.postal_code}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="dati-city">{m.people_city()}</Field.FieldLabel>
					<Input id="dati-city" autocomplete="address-level2" bind:value={address.city} />
				</Field.Field>
			</div>
			<div class="grid grid-cols-2 gap-3">
				<Field.Field>
					<Field.FieldLabel for="dati-province">{m.person_province()}</Field.FieldLabel>
					<Input id="dati-province" maxlength={2} bind:value={address.province} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="dati-country">{m.person_country()}</Field.FieldLabel>
					<Input
						id="dati-country"
						autocomplete="country"
						maxlength={2}
						bind:value={address.country}
					/>
				</Field.Field>
			</div>
		</Field.FieldGroup>
	</FormDialog>
{/if}
