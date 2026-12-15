<script lang="ts">
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import { resolve } from '$app/paths';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { dateTime, time } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Dal QR della lezione: chi della famiglia è presente. */
	let { data }: PageProps = $props();
	const lesson = $derived(data.lesson);
	const open = $derived(lesson?.people.filter((p) => !p.recorded) ?? []);
	// con un figlio solo è già spuntato
	let chosen = $derived(open.length === 1 ? [open[0].person_id] : ([] as string[]));
	let busy = $state(false);
	let done = $state(false);
	let error = $state<string | null>(null);
	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			await api('/portal/lesson-checkin', {
				method: 'POST',
				body: { code: data.code, person_ids: chosen } satisfies Schemas['CheckinInput']
			});
			done = true;
		} catch (e) {
			error = errorText(e);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{m.qr_portal_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.qr_portal_title()}
	description={lesson
		? `${lesson.offer_name} · ${dateTime(lesson.starts_at)}–${time(lesson.ends_at)}`
		: undefined}
/>

{#if done}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title>{m.qr_portal_done()}</Alert.Title>
		<Alert.Description>{m.qr_portal_done_hint()}</Alert.Description>
	</Alert.Root>
	<Button variant="outline" class="self-start" href={resolve('/portale')}
		>{m.portal_nav_overview()}</Button
	>
{:else if data.error}
	<ErrorAlert message={data.error} />
{:else if lesson && lesson.people.length === 0}
	<EmptyState title={m.qr_portal_nobody()} />
{:else if lesson}
	<form class="flex max-w-xl flex-col gap-4" onsubmit={submit}>
		{#if error}<ErrorAlert message={error} />{/if}
		<fieldset class="flex flex-col gap-2" disabled={busy}>
			<legend class="mb-2 font-medium">{m.qr_portal_who()}</legend>
			{#each lesson.people as p (p.person_id)}
				<label
					class="flex min-h-14 items-center gap-3 rounded-xl bg-card px-5 py-3 ring-1 ring-foreground/10"
				>
					<Checkbox
						disabled={p.recorded}
						checked={p.recorded || chosen.includes(p.person_id)}
						onCheckedChange={(on) =>
							(chosen = on ? [...chosen, p.person_id] : chosen.filter((id) => id !== p.person_id))}
					/>
					<span class="flex-1 font-medium">{p.name}</span>
					{#if p.recorded}<Chip tone="muted">{m.qr_portal_already()}</Chip>{/if}
				</label>
			{/each}
		</fieldset>
		{#if open.length}
			<Button type="submit" size="lg" disabled={busy || chosen.length === 0}>
				{#if busy}<Spinner data-icon="inline-start" />{/if}
				{m.qr_portal_submit()}
			</Button>
		{/if}
	</form>
{/if}
