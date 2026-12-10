<script lang="ts">
	import DateTimePicker from '#lib/components/app/date-time-picker.svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Separator } from '#lib/components/ui/separator/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le occupazioni di uno spazio nelle prossime settimane, con le chiusure da aggiungere o togliere. */
	let { space = $bindable() }: { space: Schemas['Space'] | null } = $props();

	const DAYS = 28;
	const sources: Record<string, () => string> = {
		closure: m.spaces_source_closure,
		occurrence: m.spaces_source_occurrence,
		booking: m.spaces_source_booking,
		event: m.spaces_source_event,
		shared: m.spaces_source_shared
	};
	let occupations = $state<Schemas['Occupation'][]>([]);
	let closure = $state({ starts_at: '', ends_at: '', reason: '' });
	let error = $state<string | null>(null);
	let busy = $state(false);
	const when = (o: Schemas['Occupation']) =>
		new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium', timeStyle: 'short' }).formatRange(
			new Date(o.starts_at),
			new Date(o.ends_at)
		);
	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	async function load() {
		const from = new Date(new Date().toDateString());
		const to = new Date(from.getTime() + DAYS * 86_400_000);
		occupations = await api<Schemas['Occupation'][]>(
			`/spaces/${space!.id}/occupations?from=${from.toISOString()}&to=${to.toISOString()}`
		);
	}

	$effect(() => {
		if (!space) return;
		closure = { starts_at: '', ends_at: '', reason: '' };
		error = null;
		load().catch((e) => (error = failed(e)));
	});

	async function close(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			await api(`/spaces/${space!.id}/closures`, {
				method: 'POST',
				body: {
					starts_at: new Date(closure.starts_at).toISOString(),
					ends_at: new Date(closure.ends_at).toISOString(),
					reason: closure.reason
				} satisfies Schemas['ClosureInput']
			});
			closure = { starts_at: '', ends_at: '', reason: '' };
			await load();
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
		}
	}

	async function reopen(id: string) {
		error = null;
		try {
			await api(`/space-closures/${id}`, { method: 'DELETE' });
			await load();
		} catch (e) {
			error = failed(e);
		}
	}
</script>

<Dialog.Root open={space !== null} onOpenChange={(o) => !o && (space = null)}>
	<Dialog.Content class="flex max-h-[90svh] flex-col gap-4 overflow-y-auto sm:max-w-2xl">
		<Dialog.Header>
			<Dialog.Title>{space?.name}</Dialog.Title>
			<Dialog.Description>{m.spaces_calendar_description({ days: DAYS })}</Dialog.Description>
		</Dialog.Header>
		<div class="flex flex-col gap-4">
			{#if occupations.length === 0}
				<p class="text-sm text-muted-foreground">{m.spaces_free()}</p>
			{:else}
				<ul class="flex flex-col divide-y rounded-md border text-sm">
					{#each occupations as o (o.source_id)}
						<li class="flex flex-wrap items-center gap-2 px-3 py-2">
							<span class="flex flex-1 flex-col gap-0.5">
								<span>{when(o)}</span>
								<span class="text-xs text-muted-foreground">
									{o.label ?? ''}
									{#if o.origin_space_id !== space?.id}· {m.spaces_from({
											name: o.origin_space_name
										})}{/if}
								</span>
							</span>
							<Badge variant="outline">{sources[o.source]?.() ?? o.source}</Badge>
							{#if o.source === 'closure'}
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.spaces_reopen()}
									onclick={() => reopen(o.source_id)}
								>
									<XIcon />
								</Button>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}

			<Separator />
			<form class="flex flex-col gap-4" onsubmit={close}>
				<h3 class="font-medium">{m.spaces_close()}</h3>
				<Field.FieldGroup>
					<div class="grid gap-4 sm:grid-cols-2">
						<Field.Field>
							<Field.FieldLabel for="closure-from">{m.spaces_close_from()}</Field.FieldLabel>
							<DateTimePicker id="closure-from" required bind:value={closure.starts_at} />
						</Field.Field>
						<Field.Field>
							<Field.FieldLabel for="closure-to">{m.spaces_close_to()}</Field.FieldLabel>
							<DateTimePicker id="closure-to" required bind:value={closure.ends_at} />
						</Field.Field>
					</div>
					<Field.Field>
						<Field.FieldLabel for="closure-reason">{m.spaces_close_reason()}</Field.FieldLabel>
						<Input id="closure-reason" required bind:value={closure.reason} />
					</Field.Field>
				</Field.FieldGroup>
				{#if error}<ErrorAlert message={error} />{/if}
				<Button type="submit" class="self-start" disabled={busy}>{m.spaces_close()}</Button>
			</form>
		</div>
	</Dialog.Content>
</Dialog.Root>
