<script lang="ts">
	import CardList from '#lib/components/app/card-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import CardDialog from '#lib/components/person/card-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const kinds: Record<string, () => string> = {
		fsn: m.body_kind_fsn,
		dsa: m.body_kind_dsa,
		eps: m.body_kind_eps,
		national_network: m.body_kind_national_network,
		other: m.body_kind_other
	};
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	function pick(id: string) {
		const url = resolve('/(app)/tessere');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?ente=${id}`, { reset: false });
	}

	// nuovo ente
	let bodyOpen = $state(false);
	let body = $state({ name: '', code: '', kind: 'national_network' });
	const saveBody = async () => {
		const { id } = await api<Schemas['Saved']>('/affiliation-bodies', {
			method: 'PUT',
			body: { ...body, code: body.code || slug(body.name) } satisfies Schemas['AffiliationBody']
		});
		pick(id);
	};

	// nuova tessera e numero
	let cardOpen = $state(false);
	let outcome = $state<Schemas['CardsCreated'] | null>(null);
	let numbering = $state<Schemas['Card'] | null>(null);
	let numberOpen = $state(false);
	let number = $state('');
	const saveNumber = () =>
		api(`/cards/${numbering!.id}/number`, {
			method: 'PUT',
			body: { card_number: number || null } satisfies Schemas['CardNumber']
		});
</script>

<svelte:head><title>{m.cards_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.cards_title()} count={data.cards.length} description={m.cards_description()} />

<div class="flex flex-wrap items-end justify-between gap-3">
	{#if data.bodies.length > 0}
		<Field.Field class="sm:w-80">
			<Field.FieldLabel for="cards-body">{m.cards_body()}</Field.FieldLabel>
			<Choice
				id="cards-body"
				items={data.bodies.map((b) => ({
					value: b.id!,
					label: `${b.name} · ${kinds[b.kind]?.() ?? b.kind}`
				}))}
				value={data.body}
				onchange={(v) => pick(v)}
			/>
		</Field.Field>
	{/if}
	<div class="ml-auto flex flex-wrap items-center gap-2">
		{#if data.bodies.length > 0}
			<ExportLink list="cards" params={{ affiliation_body_id: data.body }} />
		{/if}
		<Button
			size="sm"
			variant="outline"
			onclick={() => ((body = { name: '', code: '', kind: 'national_network' }), (bodyOpen = true))}
		>
			<PlusIcon data-icon="inline-start" />
			{m.cards_body_new()}
		</Button>
		{#if data.bodies.length > 0}
			<Button size="sm" onclick={() => ((outcome = null), (cardOpen = true))}>
				<PlusIcon data-icon="inline-start" />
				{m.cards_new()}
			</Button>
		{/if}
	</div>
</div>

{#if outcome}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title
			>{m.cards_created({ created: outcome.created, skipped: outcome.skipped.length })}</Alert.Title
		>
	</Alert.Root>
{/if}

{#if data.cards.length === 0}
	<Empty.Root>
		<Empty.Header><Empty.Title>{m.cards_empty()}</Empty.Title></Empty.Header>
	</Empty.Root>
{:else}
	<Card.Root class="hidden py-0 md:block">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.members_name()}</Table.Head>
					<Table.Head>{m.cards_number()}</Table.Head>
					<Table.Head>{m.cards_type()}</Table.Head>
					<Table.Head>{m.cards_validity()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.cards as c (c.id)}
					<Table.Row>
						<Table.Cell>
							<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
							<a
								class="font-semibold underline-offset-4 hover:underline"
								href={`${resolve('/(app)/persone/[id]', { id: c.person_id })}?sezione=tesseramento`}
							>
								{c.last_name}
								{c.first_name}
							</a>
						</Table.Cell>
						<Table.Cell>
							<Button
								variant="ghost"
								size="sm"
								class="font-mono"
								aria-label={m.cards_set_number({ name: `${c.first_name} ${c.last_name}` })}
								onclick={() => (
									(numbering = c),
									(number = c.card_number ?? ''),
									(numberOpen = true)
								)}
							>
								{c.card_number ?? '—'}
							</Button>
						</Table.Cell>
						<Table.Cell>{c.card_type ?? ''}</Table.Cell>
						<Table.Cell>{date(c.valid_from)} – {date(c.valid_to)}</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
	<CardList items={data.cards} key={(c) => c.id} label={m.nav_cards()}>
		{#snippet item(c)}
			<div class="flex min-w-0 flex-1 flex-col gap-1">
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
				<a
					class="font-semibold underline-offset-4 hover:underline"
					href={`${resolve('/(app)/persone/[id]', { id: c.person_id })}?sezione=tesseramento`}
					>{c.last_name} {c.first_name}</a
				>
				<span class="text-muted-foreground">
					{[c.card_type, `${date(c.valid_from)} – ${date(c.valid_to)}`].filter(Boolean).join(' · ')}
				</span>
			</div>
			<Button
				variant="outline"
				size="sm"
				class="font-mono"
				aria-label={m.cards_set_number({ name: `${c.first_name} ${c.last_name}` })}
				onclick={() => ((numbering = c), (number = c.card_number ?? ''), (numberOpen = true))}
			>
				{c.card_number ?? '—'}
			</Button>
		{/snippet}
	</CardList>
{/if}

<CardDialog
	bind:open={cardOpen}
	bodies={data.bodies}
	body={data.body}
	title={m.cards_new()}
	ondone={(o) => ((outcome = o), invalidateAll())}
/>

<FormDialog bind:open={bodyOpen} title={m.cards_body_new()} onsubmit={saveBody}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="body-name">{m.org_name()}</Field.FieldLabel>
			<Input id="body-name" required bind:value={body.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="body-kind">{m.cards_kind()}</Field.FieldLabel>
			<Choice
				id="body-kind"
				items={Object.entries(kinds).map(([code, label]) => ({ value: code, label: label() }))}
				bind:value={body.kind}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={numberOpen}
	title={numbering
		? m.cards_set_number({ name: `${numbering.first_name} ${numbering.last_name}` })
		: ''}
	onsubmit={saveNumber}
>
	<Field.Field>
		<Field.FieldLabel for="card-number-edit">{m.cards_number()}</Field.FieldLabel>
		<Input id="card-number-edit" class="font-mono" bind:value={number} />
	</Field.Field>
</FormDialog>
