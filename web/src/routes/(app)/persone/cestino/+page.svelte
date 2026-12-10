<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let error = $state<string | null>(null);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	async function restore(id: string) {
		error = null;
		try {
			await api(`/persons/${id}/restore`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head>
	<title>{m.trash_title()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.trash_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.trash_description()}</p>
</header>

{#if error}<div class="max-w-3xl"><ErrorAlert message={error} /></div>{/if}

{#if data.trash.length === 0}
	<Empty.Root class="max-w-3xl rounded-2xl border bg-card">
		<Empty.Header>
			<Empty.Title>{m.trash_empty()}</Empty.Title>
		</Empty.Header>
	</Empty.Root>
{:else}
	<Card.Root class="max-w-3xl">
		<Card.Content>
			<ul class="flex flex-col divide-y">
				{#each data.trash as person (person.id)}
					<li class="flex items-center gap-3 py-3">
						<div class="flex min-w-0 flex-1 flex-col">
							<a
								class="font-medium underline-offset-4 hover:underline"
								href={resolve('/(app)/persone/[id]', { id: person.id })}
								>{person.last_name} {person.first_name}</a
							>
							<span class="text-xs text-muted-foreground">
								{m.trash_deleted({
									date: date(person.deleted_at),
									by: person.deleted_by ?? '—',
									until: date(person.restorable_until)
								})}
							</span>
						</div>
						<Button variant="outline" size="sm" onclick={() => restore(person.id)}>
							{m.trash_restore()}
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}

<Button variant="link" class="self-start px-0" href={resolve('/(app)/persone')}>
	{m.trash_back()}
</Button>
