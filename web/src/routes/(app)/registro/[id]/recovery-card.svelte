<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Recupero di una lezione annullata: nello stesso posto e con lo stesso insegnante. */
	let { occurrence, credits }: { occurrence: Schemas['OccurrenceRow']; credits: number } = $props();

	const minutes = $derived(
		Math.round((Date.parse(occurrence.ends_at) - Date.parse(occurrence.starts_at)) / 60_000)
	);
	let form = $state({ day: '', time: '' });
	let error = $state<string | null>(null);
	let busy = $state(false);
	$effect(() => {
		const start = new Date(occurrence.starts_at);
		form = {
			day: '',
			time: `${String(start.getHours()).padStart(2, '0')}:${String(start.getMinutes()).padStart(2, '0')}`
		};
	});

	async function schedule(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const start = new Date(`${form.day}T${form.time}`);
			const made = await api<Schemas['Saved']>(`/occurrences/${occurrence.id}/recovery`, {
				method: 'POST',
				body: {
					starts_at: start.toISOString(),
					ends_at: new Date(start.getTime() + minutes * 60_000).toISOString()
				} satisfies Schemas['RecoveryInput']
			});
			await goto(resolve('/(app)/registro/[id]', { id: made.id }));
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

<PageSection title={m.recovery_title()}>
	{#snippet description()}{m.recovery_description({ count: credits })}{/snippet}
	<form class="flex flex-col gap-4" onsubmit={schedule}>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="recovery-day">{m.recovery_day()}</Field.FieldLabel>
				<DatePicker id="recovery-day" required bind:value={form.day} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="recovery-time">{m.schedules_time()}</Field.FieldLabel>
				<Input id="recovery-time" type="time" required bind:value={form.time} />
			</Field.Field>
		</div>
		{#if error}<ErrorAlert message={error} />{/if}
		<Button type="submit" variant="outline" class="self-start" disabled={busy}>
			{#if busy}<Spinner data-icon="inline-start" />{/if}
			{m.recovery_schedule()}
		</Button>
	</form>
</PageSection>
