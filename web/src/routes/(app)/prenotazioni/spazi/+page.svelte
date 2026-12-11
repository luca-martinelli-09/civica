<script lang="ts">
	import CardList from '#lib/components/app/card-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { spaceInUse, spaceKinds, spaceStatus, spaceStatusLabel } from '#lib/booking.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import CheckinDialog from './checkin-dialog.svelte';
	import type { PageProps } from './$types';

	/**
	 * Spazi ed eventi: tutto ciò che si prenota, con tipologia, stato e tag. Un evento è uno spazio
	 * di tipologia «evento» con le sue date come periodi di apertura.
	 */
	let { data }: PageProps = $props();

	let kind = $state('');
	// di base si nascondono le sale non prenotabili e quelli conclusi o annullati
	let status = $state('in_use');
	let search = $state('');
	const unitName = (id: string) => data.structure.units.find((u) => u.id === id)?.name ?? '';
	const listed = $derived(
		data.spaces
			.filter(
				(s) =>
					(!kind || s.kind === kind) &&
					(!status || (status === 'in_use' ? spaceInUse(s) : s.booking_status === status)) &&
					(!search.trim() ||
						`${s.name} ${s.tags.join(' ')}`.toLowerCase().includes(search.trim().toLowerCase()))
			)
			.sort(
				(a, b) =>
					Number(b.booking_status === 'published') - Number(a.booking_status === 'published') ||
					a.name.localeCompare(b.name)
			)
	);

	// il link diretto: la pagina pubblica per gli spazi aperti a tutti, il portale per gli altri
	let copied = $state<string | null>(null);
	async function copyLink(s: Schemas['Space']) {
		const settings = await api<Schemas['BookingSettings']>(`/spaces/${s.id}/booking-settings`);
		const page = settings.access === 'public' ? '/prenota' : '/portale/prenota';
		const link = `${location.origin}${page}?${new URLSearchParams({ spazio: s.code })}`;
		await navigator.clipboard.writeText(link).catch(() => prompt(m.bookable_link(), link));
		copied = s.id;
		setTimeout(() => (copied = null), 2000);
	}
	let entries = $state<Schemas['Space'] | null>(null);
	// nuovo spazio o evento: nome, sezione e tipologia, poi le impostazioni di prenotazione
	let creating = $state(false);
	let form = $state({ name: '', section_id: '', kind: 'event' });
	function startNew() {
		form = { name: '', section_id: data.structure.units[0]?.id ?? '', kind: 'event' };
		creating = true;
	}
	async function create() {
		const made = await api<Schemas['Saved']>('/spaces', {
			method: 'POST',
			body: {
				name: form.name,
				code: `${slug(form.name)}-${Date.now().toString(36)}`,
				section_id: form.section_id,
				parent_space_id: null,
				capacity: null,
				active: true
			} satisfies Schemas['SpaceInput']
		});
		const settings = await api<Schemas['BookingSettings']>(`/spaces/${made.id}/booking-settings`);
		await api(`/spaces/${made.id}/booking-settings`, {
			method: 'PUT',
			body: { ...settings, kind: form.kind } satisfies Schemas['BookingSettings']
		});
		creating = false;
		await goto(resolve('/(app)/prenotazioni/spazi/[id]', { id: made.id }));
	}
</script>

<svelte:head><title>{m.nav_bookable()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.nav_bookable()} description={m.bookable_description()}>
	<Button onclick={startNew}>
		<PlusIcon data-icon="inline-start" />
		{m.bookable_new()}
	</Button>
</PageHeader>

<Card.Root>
	<Card.Content class="flex flex-col gap-4">
		<div class="grid gap-3 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="bookable-search">{m.bookable_search()}</Field.FieldLabel>
				<Input id="bookable-search" autocomplete="off" bind:value={search} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bookable-kind">{m.space_kind()}</Field.FieldLabel>
				<Choice
					id="bookable-kind"
					items={[
						{ value: '', label: m.bookings_filter_all_kinds() },
						...Object.entries(spaceKinds).map(([value, label]) => ({ value, label: label() }))
					]}
					bind:value={kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="bookable-status">{m.space_status()}</Field.FieldLabel>
				<Choice
					id="bookable-status"
					items={[
						{ value: 'in_use', label: m.bookable_filter_current() },
						{ value: '', label: m.bookings_filter_all() },
						...Object.entries(spaceStatus).map(([value, label]) => ({
							value,
							label:
								value === 'draft'
									? `${label()} / ${m.space_status_not_bookable().toLowerCase()}`
									: label()
						}))
					]}
					bind:value={status}
				/>
			</Field.Field>
		</div>
		{#if listed.length === 0}
			<p class="text-sm text-muted-foreground">{m.bookable_none()}</p>
		{:else}
			<div class="hidden md:block">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>{m.org_name()}</Table.Head>
							<Table.Head>{m.space_kind()}</Table.Head>
							<Table.Head>{m.space_status()}</Table.Head>
							<Table.Head>{m.space_tags()}</Table.Head>
							<Table.Head><span class="sr-only">{m.widget_actions()}</span></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each listed as s (s.id)}
							<Table.Row>
								<Table.Cell>
									<span class="flex flex-col">
										<span class="font-medium">{s.name}</span>
										<span class="text-xs text-muted-foreground">{unitName(s.section_id)}</span>
									</span>
								</Table.Cell>
								<Table.Cell>{spaceKinds[s.kind]?.() ?? s.kind}</Table.Cell>
								<Table.Cell>
									<Badge variant={s.booking_status === 'published' ? 'secondary' : 'outline'}>
										{spaceStatusLabel(s.booking_status, s.kind)}
									</Badge>
								</Table.Cell>
								<Table.Cell>
									<span class="flex flex-wrap gap-1">
										{#each s.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
									</span>
								</Table.Cell>
								<Table.Cell class="text-right whitespace-nowrap">
									{#if ['published', 'hidden'].includes(s.booking_status)}
										<Button variant="ghost" size="sm" onclick={() => copyLink(s)}>
											{copied === s.id ? m.bookable_link_copied() : m.bookable_link()}
										</Button>
									{/if}
									<Button variant="ghost" size="sm" onclick={() => (entries = s)}>
										{m.checkin_title()}
									</Button>
									<Button
										variant="outline"
										size="sm"
										href={resolve('/(app)/prenotazioni/spazi/[id]', { id: s.id })}
									>
										{m.bookable_settings()}
									</Button>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</div>
			<CardList items={listed} key={(s) => s.id} label={m.nav_bookable()}>
				{#snippet item(s)}
					<div class="flex min-w-0 flex-1 flex-col gap-1">
						<span class="flex items-start gap-2">
							<span class="min-w-0 flex-1 font-medium">{s.name}</span>
							<Badge variant={s.booking_status === 'published' ? 'secondary' : 'outline'}>
								{spaceStatusLabel(s.booking_status, s.kind)}
							</Badge>
						</span>
						<span class="text-muted-foreground">
							{[spaceKinds[s.kind]?.() ?? s.kind, unitName(s.section_id)]
								.filter(Boolean)
								.join(' · ')}
						</span>
						{#if s.tags.length}
							<span class="flex flex-wrap gap-1">
								{#each s.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
							</span>
						{/if}
						<span class="flex flex-wrap gap-2 pt-1">
							<Button
								variant="outline"
								size="sm"
								href={resolve('/(app)/prenotazioni/spazi/[id]', { id: s.id })}
							>
								{m.bookable_settings()}
							</Button>
							<Button variant="ghost" size="sm" onclick={() => (entries = s)}>
								{m.checkin_title()}
							</Button>
							{#if ['published', 'hidden'].includes(s.booking_status)}
								<Button variant="ghost" size="sm" onclick={() => copyLink(s)}>
									{copied === s.id ? m.bookable_link_copied() : m.bookable_link()}
								</Button>
							{/if}
						</span>
					</div>
				{/snippet}
			</CardList>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog bind:open={creating} title={m.bookable_new()} onsubmit={create}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="new-name">{m.org_name()}</Field.FieldLabel>
			<Input id="new-name" required bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="new-kind">{m.space_kind()}</Field.FieldLabel>
				<Choice
					id="new-kind"
					items={Object.entries(spaceKinds).map(([value, label]) => ({ value, label: label() }))}
					bind:value={form.kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="new-section">{m.bookable_section()}</Field.FieldLabel>
				<Choice
					id="new-section"
					items={data.structure.units.map((u) => ({ value: u.id, label: u.name }))}
					bind:value={form.section_id}
				/>
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.bookable_new_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<CheckinDialog bind:space={entries} />
