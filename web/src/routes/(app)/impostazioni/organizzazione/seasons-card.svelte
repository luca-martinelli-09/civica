<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { seasons }: { seasons: Schemas['Season'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state<Schemas['SeasonInput']>({
		code: '',
		starts_on: '',
		ends_on: '',
		status: 'draft'
	});

	const statusLabel: Record<string, () => string> = {
		draft: m.season_draft,
		open: m.season_open,
		closed: m.season_closed
	};
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	/** La prossima stagione proposta: settembre–agosto dopo l'ultima. */
	function next(): Schemas['SeasonInput'] {
		const last = seasons[0];
		const year = last ? new Date(last.ends_on).getFullYear() : new Date().getFullYear();
		return {
			code: `${year}/${String(year + 1).slice(2)}`,
			starts_on: `${year}-09-01`,
			ends_on: `${year + 1}-08-31`,
			status: 'draft'
		};
	}

	function edit(season?: Schemas['Season']) {
		editing = season?.id ?? null;
		form = season ? { ...season, status: season.status as Schemas['SeasonStatus'] } : next();
		open = true;
	}

	const save = () =>
		editing
			? api(`/seasons/${editing}`, { method: 'PUT', body: form })
			: api('/seasons', { method: 'POST', body: form });
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.org_seasons()}</h2></Card.Title>
		<Card.Description>{m.org_seasons_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if seasons.length === 0}
			<p class="text-sm text-muted-foreground">{m.org_seasons_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each seasons as season (season.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{season.code}</span>
							<span class="text-xs text-muted-foreground">
								{date(season.starts_on)} – {date(season.ends_on)}
							</span>
						</div>
						<Badge variant={season.status === 'open' ? 'default' : 'secondary'}>
							{statusLabel[season.status]?.() ?? season.status}
						</Badge>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_edit({ name: season.code })}
							onclick={() => edit(season)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.org_season_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.code : m.org_season_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="season-code">{m.org_name()}</Field.FieldLabel>
			<Input id="season-code" required bind:value={form.code} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="season-start">{m.season_starts()}</Field.FieldLabel>
				<Input id="season-start" type="date" required bind:value={form.starts_on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="season-end">{m.season_ends()}</Field.FieldLabel>
				<Input id="season-end" type="date" required bind:value={form.ends_on} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="season-status">{m.season_status()}</Field.FieldLabel>
			<Choice
				id="season-status"
				items={Object.entries(statusLabel).map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.status}
			/>
			<Field.FieldDescription>{m.season_status_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
