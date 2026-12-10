<script lang="ts">
	import CalendarIcon from '@lucide/svelte/icons/calendar-x';
	import TicketIcon from '@lucide/svelte/icons/calendar-check';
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
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import BookingDialog from '../../prenotazioni/spazi/booking-dialog.svelte';
	import SpaceDialog from './space-dialog.svelte';

	/** Spazi delle sezioni: palestre, aule, campi; uno spazio può contenerne altri (le due metà). */
	let { spaces, structure }: { spaces: Schemas['Space'][]; structure: Schemas['Structure'] } =
		$props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	let shown = $state<Schemas['Space'] | null>(null);
	let booking = $state<Schemas['Space'] | null>(null);
	type Form = Omit<Schemas['SpaceInput'], 'parent_space_id' | 'capacity'> & {
		parent_space_id: string;
		capacity: number | null;
	};
	let form = $state<Form>({
		section_id: '',
		parent_space_id: '',
		code: '',
		name: '',
		capacity: null,
		active: true
	});

	const unitName = (id: string) => structure.units.find((u) => u.id === id)?.name ?? '';
	// in profondità: ogni spazio sotto quello che lo contiene
	const tree = $derived.by(() => {
		const out: { space: Schemas['Space']; depth: number }[] = [];
		const walk = (parent: string | null, depth: number) => {
			for (const s of spaces.filter((s) => (s.parent_space_id ?? null) === parent)) {
				out.push({ space: s, depth });
				walk(s.id, depth + 1);
			}
		};
		walk(null, 0);
		return out;
	});

	function edit(space?: Schemas['Space']) {
		editing = space?.id ?? null;
		codeTouched = !!space;
		form = space
			? { ...space, parent_space_id: space.parent_space_id ?? '', capacity: space.capacity ?? null }
			: {
					section_id: structure.units[0]?.id ?? '',
					parent_space_id: '',
					code: '',
					name: '',
					capacity: null,
					active: true
				};
		open = true;
	}

	function save() {
		const body: Schemas['SpaceInput'] = {
			...form,
			parent_space_id: form.parent_space_id || null,
			capacity: form.capacity || null
		};
		return editing
			? api(`/spaces/${editing}`, { method: 'PUT', body })
			: api('/spaces', { method: 'POST', body });
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.spaces_title()}</h2></Card.Title>
		<Card.Description>{m.spaces_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if spaces.length === 0}
			<p class="text-sm text-muted-foreground">{m.spaces_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each tree as { space, depth } (space.id)}
					<li
						class="flex items-center gap-3 py-2 pr-3"
						style:padding-left="{0.75 + depth * 1.5}rem"
						class:opacity-60={!space.active}
					>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="truncate font-medium">{space.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								{#if space.capacity}<Badge variant="secondary"
										>{m.spaces_capacity_short({ n: space.capacity })}</Badge
									>{/if}
								{#if !space.active}<Badge variant="outline">{m.org_inactive()}</Badge>{/if}
								<span>{unitName(space.section_id)}</span>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.booking_settings_title({ name: space.name })}
							onclick={() => (booking = space)}
						>
							<TicketIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.spaces_calendar({ name: space.name })}
							onclick={() => (shown = space)}
						>
							<CalendarIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_edit({ name: space.name })}
							onclick={() => edit(space)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
	<Card.Footer>
		<Button variant="outline" disabled={structure.units.length === 0} onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.spaces_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.spaces_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="space-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="space-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="space-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-section">{m.spaces_section()}</Field.FieldLabel>
			<Choice
				id="space-section"
				items={structure.units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section_id}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-parent">{m.spaces_parent()}</Field.FieldLabel>
			<Choice
				id="space-parent"
				items={[
					{ value: '', label: '—' },
					...spaces.filter((s) => s.id !== editing).map((s) => ({ value: s.id, label: s.name }))
				]}
				bind:value={form.parent_space_id}
			/>
			<Field.FieldDescription>{m.spaces_parent_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="space-capacity">{m.spaces_capacity()}</Field.FieldLabel>
			<Input id="space-capacity" type="number" min="1" bind:value={form.capacity} />
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="space-active">{m.org_active()}</Field.FieldLabel>
			<Switch id="space-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<SpaceDialog bind:space={shown} />
<BookingDialog bind:space={booking} />
